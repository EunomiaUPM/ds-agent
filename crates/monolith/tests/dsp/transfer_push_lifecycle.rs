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

//! DSP HTTP PUSH `INFINITE` lifecycle (`SUSPEND`/`RESUME`, simulated restart + `RUNTIME_JSON`
//! unsubscription on `TERMINATE`), and `bff-rpc/setup-request` (`AutoStartWorker`) end-to-end.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use common::eunomia::{
    EUNOMIA_CATALOG_CONTEXT_URL, EUNOMIA_CONNECTOR_CONTEXT_URL, EUNOMIA_CONTEXT_URL,
};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use ymir_core::client::ClientTrait;
use ymir_core::types::http::HttpBody;
use ymir_core::utils::http_client;

use crate::negotiation::negotiate_to_finalized;
use crate::support::dataspace::{Dataspace, CONSUMER_DID, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::transfer::{
    local_proxy_endpoint, process_id_by_provider_pid, proxy_get, wait_for_dsp_state,
};

#[derive(Clone, Default)]
struct UpstreamHookState {
    callback_url: Arc<Mutex<Option<String>>>,
    unsubscribed: Arc<Mutex<Vec<String>>>,
}

/// `bff-rpc/setup-request` marks `autoStart: true`, driving `AutoStartWorker` to transition both
/// Provider and Consumer from `REQUESTED` to `STARTED` automatically and enabling immediate data pulls.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn bff_rpc_setup_request_auto_starts_transfer_via_autostart_worker() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let backend_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_addr = backend_listener.local_addr().unwrap();
    let backend_task = tokio::spawn(async move {
        let app = Router::new().route(
            "/sensors",
            get(|| async { Json(json!({"autoStarted": true})) }),
        );
        let _ = axum::serve(backend_listener, app).await;
    });

    let ds = Dataspace::start().await;
    let negotiated = negotiate_to_finalized(&ds).await;
    let (provider, consumer) = (&ds.provider, &ds.consumer);

    provider
        .post(
            "/api/v1/connector/templates",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorTemplate",
                "name": "autostart-pull",
                "version": "1.0",
                "authentication": {"type": "NO_AUTH"},
                "interaction": {
                    "mode": "PULL",
                    "lifetime": "INFINITE",
                    "dataAccess": {
                        "protocol": "HTTP",
                        "urlTemplate": format!("http://{backend_addr}/sensors"),
                        "method": ["GET"]
                    }
                },
                "parameters": []
            }),
        )
        .await;
    provider
        .post(
            "/api/v1/connector/instances",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorInstance",
                "templateName": "autostart-pull",
                "templateVersion": "1.0",
                "distributionId": negotiated.offer.distribution_id,
                "parameters": {}
            }),
        )
        .await;

    let requested = consumer
        .post(
            "/dsp/current/transfers/bff-rpc/setup-request",
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferRequestMessage",
                "associatedAgentPeer": PROVIDER_DID,
                "agreementId": negotiated.agreement["id"],
                "format": "http+pull",
                "providerAddress": provider.url("/dsp/current"),
            }),
        )
        .await;
    let model = &requested["transferAgentModel"];
    let consumer_id = model["id"].as_str().unwrap().to_string();
    let consumer_pid = model["correlation"]["consumerPid"]
        .as_str()
        .unwrap()
        .to_string();
    let provider_pid = model["correlation"]["providerPid"]
        .as_str()
        .unwrap()
        .to_string();

    // Without calling `setup-start`, `AutoStartWorker` transitions both sides to `STARTED`.
    wait_for_dsp_state(provider, TO_PROVIDER, &provider_pid, "STARTED").await;
    wait_for_dsp_state(consumer, TO_CONSUMER, &consumer_pid, "STARTED").await;

    let (proxy_url, proxy_tok) = local_proxy_endpoint(consumer, &consumer_id).await;
    let (status, body) = proxy_get(&proxy_url, proxy_tok.as_deref()).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["autoStarted"],
        true
    );

    backend_task.abort();
}

/// HTTP PUSH `INFINITE` delivers events while `STARTED`, blocks delivery while `SUSPENDED`,
/// resumes cleanly on `RESUME`, and invokes `DELETE` with `RUNTIME_JSON` upon `TERMINATE`.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn http_push_infinite_supports_suspend_resume_and_runtime_json_unsubscribe_on_terminate() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let hook_state = UpstreamHookState::default();
    let prod_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let prod_addr = prod_listener.local_addr().unwrap();
    let prod_router = Router::new()
        .route(
            "/subs",
            post(
                |State(st): State<UpstreamHookState>, Json(body): Json<Value>| async move {
                    *st.callback_url.lock().unwrap() =
                        body["callback"].as_str().map(str::to_string);
                    (StatusCode::CREATED, Json(json!({"id": "hook-inf-42"})))
                },
            ),
        )
        .route(
            "/subs/{id}",
            delete(
                |State(st): State<UpstreamHookState>, Path(id): Path<String>| async move {
                    st.unsubscribed.lock().unwrap().push(id);
                    StatusCode::NO_CONTENT
                },
            ),
        )
        .with_state(hook_state.clone());
    let prod_task = tokio::spawn(async move {
        let _ = axum::serve(prod_listener, prod_router).await;
    });

    let sink_items: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_cl = sink_items.clone();
    let sink_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sink_addr = sink_listener.local_addr().unwrap();
    let sink_task = tokio::spawn(async move {
        let app = Router::new().route(
            "/sink",
            post(move |Json(payload): Json<Value>| {
                let sink_cl = sink_cl.clone();
                async move {
                    sink_cl.lock().unwrap().push(payload);
                    StatusCode::OK
                }
            }),
        );
        let _ = axum::serve(sink_listener, app).await;
    });

    let ds = Dataspace::start().await;
    let negotiated = negotiate_to_finalized(&ds).await;
    let (provider, consumer) = (&ds.provider, &ds.consumer);

    let svc = provider
        .get("/api/v1/catalog-agent/data-services/main")
        .await;
    let push_dist = provider
        .post(
            "/api/v1/catalog-agent/distributions",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Distribution",
                "title": {"en": "Infinite Push"},
                "accessService": [svc["@id"]],
                "ofDataset": negotiated.offer.dataset_id,
                "format": "http+push"
            }),
        )
        .await;

    provider
        .post(
            "/api/v1/connector/templates",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorTemplate",
                "name": "inf-push-tpl",
                "version": "1.0",
                "authentication": {"type": "NO_AUTH"},
                "interaction": {
                    "mode": "PUSH",
                    "lifetime": "INFINITE",
                    "subscribe": {
                        "protocol": "HTTP",
                        "urlTemplate": format!("http://{prod_addr}/subs"),
                        "method": ["POST"],
                        "bodyTemplate": format!("{{\"callback\":\"{}{{{{__RUNTIME_INGRESS__}}}}\"}}", provider.base_url)
                    },
                    "unsubscribe": {
                        "protocol": "HTTP",
                        "urlTemplate": format!("http://{prod_addr}/subs/{{{{__RUNTIME_JSON_{{.subscription.id}}__}}}}"),
                        "method": ["DELETE"]
                    }
                },
                "parameters": []
            }),
        )
        .await;
    provider
        .post(
            "/api/v1/connector/instances",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorInstance",
                "templateName": "inf-push-tpl",
                "templateVersion": "1.0",
                "distributionId": push_dist["@id"],
                "parameters": {}
            }),
        )
        .await;

    let req = consumer
        .post(
            "/dsp/current/transfers/rpc/setup-request",
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferRequestMessage",
                "associatedAgentPeer": PROVIDER_DID,
                "agreementId": negotiated.agreement["id"],
                "format": "http+push",
                "providerAddress": provider.url("/dsp/current"),
                "dataAddress": {
                    "@type": "DataAddress",
                    "endpointType": "HTTP",
                    "endpoint": format!("http://{sink_addr}/sink")
                }
            }),
        )
        .await;
    let consumer_id = req["transferAgentModel"]["id"].clone();
    let consumer_pid = req["transferAgentModel"]["correlation"]["consumerPid"]
        .as_str()
        .unwrap()
        .to_string();
    let provider_pid = req["transferAgentModel"]["correlation"]["providerPid"]
        .as_str()
        .unwrap()
        .to_string();
    let provider_id = process_id_by_provider_pid(provider, &provider_pid).await;

    provider
        .post(
            "/dsp/current/transfers/rpc/setup-start",
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferStartMessage",
                "@id": provider_id
            }),
        )
        .await;

    let cb = hook_state
        .callback_url
        .lock()
        .unwrap()
        .clone()
        .expect("callback registered");

    // 1. Event #1 delivered while STARTED.
    let r1 = http_client()
        .post(&cb, None, HttpBody::Json(json!({"seq": 1})))
        .await
        .unwrap();
    assert_eq!(r1.status(), StatusCode::OK);
    assert_eq!(sink_items.lock().unwrap().len(), 1);

    // 2. Suspend -> push rejected while SUSPENDED -> sink stays at 1.
    provider
        .post(
            "/dsp/current/transfers/rpc/setup-suspension",
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferSuspensionMessage",
                "@id": provider_id
            }),
        )
        .await;
    wait_for_dsp_state(consumer, TO_CONSUMER, &consumer_pid, "SUSPENDED").await;

    let paused_res = http_client()
        .post(&cb, None, HttpBody::Json(json!({"seq": 99})))
        .await;
    let paused_code = match paused_res {
        Ok(r) => r.status().as_u16(),
        Err(ymir_core::errors::Errors::PetitionError { info, .. }) => info.status_code.as_u16(),
        Err(e) => panic!("{e:?}"),
    };
    assert!(
        paused_code >= 400,
        "push must be rejected while SUSPENDED, got {paused_code}"
    );
    assert_eq!(sink_items.lock().unwrap().len(), 1);

    // 3. Resume -> new callback works -> Event #2 delivered.
    provider
        .post(
            "/dsp/current/transfers/rpc/setup-start",
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferStartMessage",
                "@id": provider_id
            }),
        )
        .await;
    wait_for_dsp_state(consumer, TO_CONSUMER, &consumer_pid, "STARTED").await;
    let cb2 = hook_state.callback_url.lock().unwrap().clone().unwrap();
    let r2 = http_client()
        .post(&cb2, None, HttpBody::Json(json!({"seq": 2})))
        .await
        .unwrap();
    assert_eq!(r2.status(), StatusCode::OK);
    assert_eq!(sink_items.lock().unwrap().len(), 2);

    // 4. Terminate -> calls DELETE /subs/hook-inf-42 via `RUNTIME_JSON`.
    let _ = CONSUMER_DID;
    consumer
        .post(
            "/dsp/current/transfers/rpc/setup-termination",
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferTerminationMessage",
                "@id": consumer_id
            }),
        )
        .await;
    wait_for_dsp_state(provider, TO_PROVIDER, &provider_pid, "TERMINATED").await;

    tokio::time::timeout(Duration::from_secs(3), async {
        loop {
            if hook_state
                .unsubscribed
                .lock()
                .unwrap()
                .iter()
                .any(|id| id == "hook-inf-42")
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("DELETE unsubscribe with RUNTIME_JSON id called on TERMINATE");

    prod_task.abort();
    sink_task.abort();
}
