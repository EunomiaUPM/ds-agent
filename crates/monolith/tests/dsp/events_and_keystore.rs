/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */
//! Full-monolith verification of signed event webhooks + DLQ replay, `PUT /api/v1/keystore/live/{section}`
//! hot-reload and restart persistence, public `/open/urn:schema:*` dereferencing and
//! `/open/urn:agreement:*` visibility.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::net::TcpListener;

use crate::negotiation::negotiate_to_finalized;
use crate::support::auth_stub::StubAuth;
use crate::support::dataspace::{Dataspace, CONSUMER_DID, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::support::participant::{Participant, ParticipantOptions};

/// Verifies `/open/urn:schema:*` resolution once published, an active agreement at `/open` once published,
/// plus `PUT /api/v1/keystore/live/{section}` immediate effect, 409 CAS, and boot persistence across restarts.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn public_open_schema_and_agreement_refs_and_keystore_live_hot_reload_across_restart() {
    let ds = Dataspace::start().await;
    let negotiated = negotiate_to_finalized(&ds).await;
    let provider = ds.provider;

    // 1. Create a Public hosted JSON Schema and dereference it without authentication at `/open/...`.
    let created_schema = provider
        .post(
            "/api/v1/catalog-agent/schemas",
            json!({
                "title": "ChargingStationTelemetry",
                "description": "EV telemetry payload",
                "visibility": "Public",
                "schema": {
                    "type": "object",
                    "required": ["station", "kwh"],
                    "properties": {
                        "station": {"type": "string"},
                        "kwh": {"type": "number"}
                    }
                }
            }),
        )
        .await;
    let schema_id = created_schema["id"]
        .as_str()
        .expect("schema id")
        .to_string();
    let schema_ver = created_schema["version"].as_i64().unwrap_or(1);

    // A hosted schema is only public once a published dataset conforms to it.
    let main_cat = provider.get("/api/v1/catalog-agent/catalogs/main").await;
    let dataset = provider
        .post(
            "/api/v1/catalog-agent/datasets",
            json!({
                "@context": common::eunomia::EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Dataset",
                "title": {"en": "ChargingStations"},
                "inCatalog": main_cat["@id"],
                "schema": created_schema["url"]
            }),
        )
        .await;
    let dataset_id = dataset["@id"].as_str().expect("dataset @id");
    let (pub_status, published) = provider
        .post_raw(
            &format!("/api/v1/catalog-agent/datasets/{dataset_id}/publish"),
            &json!({}),
        )
        .await;
    assert!(matches!(pub_status, 200 | 204), "{published}");
    let (s_open, open_schema) = provider
        .get_unauthenticated_raw(&format!("/open/{schema_id}?version={schema_ver}"))
        .await;
    assert_eq!(s_open, 200, "{open_schema}");
    assert_eq!(open_schema["properties"]["station"]["type"], "string");

    // 2. A finalized agreement stays off `/open/{agreement_id}` until it is published;
    //    unfinished ones are covered by the agent's tests.
    let agr_id = negotiated.agreement["id"].as_str().unwrap();
    let (hidden, body) = provider
        .get_unauthenticated_raw(&format!("/open/{agr_id}"))
        .await;
    assert_eq!(
        hidden, 404,
        "unpublished agreement must not resolve: {body}"
    );
    let (pub_agr, body) = provider
        .put_raw(
            &format!("/api/v1/negotiation-agent/agreements/{agr_id}/published"),
            &json!({"published": true}),
        )
        .await;
    assert_eq!(pub_agr, 200, "{body}");
    let (a_open, open_agr) = provider
        .get_unauthenticated_raw(&format!("/open/{agr_id}"))
        .await;
    assert_eq!(a_open, 200, "{open_agr}");
    assert_eq!(open_agr["@id"], agr_id, "{open_agr}");

    // 3. `GET /api/v1/keystore/live/{section}` -> `PUT` -> `409` on stale version -> restart persistence.
    let client = provider.get("/api/v1/keystore/live/client").await;
    let mut client_val = client["value"].clone();
    client_val["class_id"] = json!("ProdProviderNode");
    let (client_status, client_view) = provider
        .put_raw(
            "/api/v1/keystore/live/client",
            &json!({
                "value": client_val,
                "expectedVersion": client["version"]
            }),
        )
        .await;
    assert_eq!(client_status, 200, "{client_view}");

    let proxy = provider.get("/api/v1/keystore/live/proxy").await;
    let mut updated_val = proxy["value"].clone();
    updated_val["max_retries"] = json!(7);

    let (put_status, put_view) = provider
        .put_raw(
            "/api/v1/keystore/live/proxy",
            &json!({
                "value": updated_val,
                "expectedVersion": proxy["version"]
            }),
        )
        .await;
    assert_eq!(put_status, 200, "{put_view}");
    let new_ver = put_view["version"].as_u64().expect("saved version");

    let (conflict_status, _) = provider
        .put_raw(
            "/api/v1/keystore/live/proxy",
            &json!({
                "value": updated_val,
                "expectedVersion": null
            }),
        )
        .await;
    assert_eq!(conflict_status, 409);

    // Restart participant on the same database and assert the saved sections come back (`max_retries = 7`);
    // no other participant may compose its own sections until the values are read back.
    let _only_us = Participant::exclusive_live_config().await;
    let tenant = provider.tenant.clone();
    let db = provider.into_database();
    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url2 = format!(
        "http://127.0.0.1:{}",
        listener2.local_addr().unwrap().port()
    );
    let auth2 = StubAuth::ports(
        &tenant,
        (PROVIDER_DID, &url2),
        (CONSUMER_DID, "http://127.0.0.1:9"),
        TO_CONSUMER,
        TO_PROVIDER,
    );
    let restarted = Participant::start_on_database(
        PROVIDER_DID,
        &tenant,
        listener2,
        auth2,
        ParticipantOptions {
            holds_live_config: true,
            ..ParticipantOptions::default()
        },
        db,
    )
    .await;
    let after_client = restarted.get("/api/v1/keystore/live/client").await;
    assert_eq!(after_client["value"]["class_id"], "ProdProviderNode");
    let after_proxy = restarted.get("/api/v1/keystore/live/proxy").await;
    assert_eq!(after_proxy["version"], json!(new_ver));
    assert_eq!(after_proxy["value"]["max_retries"], 7);
}

type WebhookCapture = Vec<(Option<String>, Value)>;

/// Verifies HMAC-signed webhook delivery, non-retryable failure routing to DLQ, and manual DLQ replay.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn signed_event_webhook_delivers_routes_failures_to_dlq_and_replays() {
    let fail_mode = Arc::new(AtomicBool::new(false));
    let fail_cl = fail_mode.clone();
    let received: Arc<Mutex<WebhookCapture>> = Arc::new(Mutex::new(Vec::new()));
    let rec_cl = received.clone();

    let hook_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let hook_addr = hook_listener.local_addr().unwrap();
    let hook_task = tokio::spawn(async move {
        let app = Router::new().route(
            "/events-hook",
            post(move |headers: HeaderMap, Json(body): Json<Value>| {
                let fail_cl = fail_cl.clone();
                let rec_cl = rec_cl.clone();
                async move {
                    if fail_cl.load(Ordering::SeqCst) {
                        // 400 Bad Request is non-retryable -> immediate DLQ entry!
                        return StatusCode::BAD_REQUEST;
                    }
                    let sig = headers
                        .get("x-eunomia-signature")
                        .or_else(|| headers.get("x-hub-signature-256"))
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_string);
                    rec_cl.lock().unwrap().push((sig, body));
                    StatusCode::OK
                }
            }),
        );
        let _ = axum::serve(hook_listener, app).await;
    });

    // Note: in local/dev participant config (`is_local: true`), local webhook callbacks are permitted.
    let ds = Dataspace::start().await;
    let p = &ds.provider;

    let (sub_code, sub) = p
        .post_raw(
            "/api/v1/events/subscriptions",
            &json!({
                "topic_pattern": "keystore_parameters:**",
                "callback_address": format!("http://{hook_addr}/events-hook"),
                "secret": "webhook-hmac-signing-secret-123",
                "retry_limit": 1
            }),
        )
        .await;
    assert!(
        matches!(sub_code, 200 | 201),
        "unexpected subscription status {sub_code}: {sub}"
    );
    {
        // 1. Trigger a parameter write -> signed webhook delivered!
        p.post(
            "/api/v1/keystore/parameters",
            json!({"key": "/hook/p1", "value": "ok"}),
        )
        .await;

        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if !received.lock().unwrap().is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("signed webhook delivered");
        assert!(
            received.lock().unwrap()[0].0.is_some(),
            "webhook must carry HMAC signature header"
        );

        // 2. Flip webhook to return 400 -> write parameter -> lands in DLQ -> flip back to 200 -> replay DLQ!
        fail_mode.store(true, Ordering::SeqCst);
        p.post(
            "/api/v1/keystore/parameters",
            json!({"key": "/hook/p2", "value": "dlq-me"}),
        )
        .await;

        let dlq_id = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let dlq = p.get("/api/v1/events/dlq").await;
                if let Some(id) = dlq["items"]
                    .as_array()
                    .and_then(|arr| arr.first())
                    .and_then(|item| item["id"].as_str())
                {
                    return id.to_string();
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        })
        .await
        .expect("failed webhook delivery routed to DLQ");

        fail_mode.store(false, Ordering::SeqCst);
        let before_count = received.lock().unwrap().len();
        let (rep_code, rep_body) = p
            .post_raw(&format!("/api/v1/events/dlq/{dlq_id}/replay"), &json!({}))
            .await;
        assert_eq!(rep_code, 200, "{rep_body}");
        assert!(received.lock().unwrap().len() > before_count);
    }

    hook_task.abort();
}
