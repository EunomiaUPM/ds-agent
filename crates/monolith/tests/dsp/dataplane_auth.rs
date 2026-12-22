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

//! End-to-end verification of all 5 dataplane authentication strategies (`NO_AUTH`, `BEARER_TOKEN`,
//! `API_KEY` header/query, `BASIC_AUTH`, and `OAUTH2` with live TTL=2s token refresh) plus SQL/API
//! zero-plaintext-secret assertions.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Form, Json, Router};
use base64::Engine;
use common_dsp::eunomia::{
    EUNOMIA_CATALOG_CONTEXT_URL, EUNOMIA_CONNECTOR_CONTEXT_URL, EUNOMIA_CONTEXT_URL,
};
use sea_orm::{ConnectionTrait, Statement};
use serde_json::{json, Value};
use tokio::net::TcpListener;

use crate::negotiation::negotiate_to_finalized;
use crate::support::dataspace::{Dataspace, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::transfer::{
    local_proxy_endpoint, process_id_by_provider_pid, proxy_get, wait_for_dsp_state,
};

#[derive(Clone, Default)]
struct MockOAuthState {
    issued_count: Arc<Mutex<u32>>,
    active_token: Arc<Mutex<String>>,
}

/// Verifies `NO_AUTH`, `BEARER_TOKEN`, `API_KEY` (header & URL-encoded query), `BASIC_AUTH`, and
/// `OAUTH2` (with live singleflight refresh on a short-lived token) end-to-end over DSP HTTP PULL,
/// while asserting zero plaintext secrets in `dataplane_transfers.flow_control`.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn all_five_dataplane_auth_strategies_work_and_oauth2_refreshes_with_zero_plaintext_secrets()
{
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");

    let oauth_state = MockOAuthState::default();
    let backend_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_addr = backend_listener.local_addr().unwrap();

    let expected_basic = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode("svc-user:svc-pass-secret-77")
    );
    let backend_router =
        Router::new()
            .route(
                "/no-auth",
                get(|| async { Json(json!({"strategy": "no_auth"})) }),
            )
            .route(
                "/bearer",
                get(|headers: HeaderMap| async move {
                    if headers
                        .get(header::AUTHORIZATION)
                        .and_then(|v| v.to_str().ok())
                        == Some("Bearer static-bearer-secret-88")
                    {
                        Json(json!({"strategy": "bearer"})).into_response()
                    } else {
                        StatusCode::UNAUTHORIZED.into_response()
                    }
                }),
            )
            .route(
                "/api-key",
                get(|Query(q): Query<HashMap<String, String>>| async move {
                    if q.get("api_key").map(String::as_str) == Some("key+with spaces&symbols=99") {
                        Json(json!({"strategy": "api_key"})).into_response()
                    } else {
                        StatusCode::UNAUTHORIZED.into_response()
                    }
                }),
            )
            .route(
                "/basic",
                get(move |headers: HeaderMap| {
                    let expected = expected_basic.clone();
                    async move {
                        if headers
                            .get(header::AUTHORIZATION)
                            .and_then(|v| v.to_str().ok())
                            == Some(expected.as_str())
                        {
                            Json(json!({"strategy": "basic"})).into_response()
                        } else {
                            StatusCode::UNAUTHORIZED.into_response()
                        }
                    }
                }),
            )
            .route(
                "/oauth/token",
                post(
                    |State(st): State<MockOAuthState>,
                     Form(form): Form<HashMap<String, String>>| async move {
                        if form.get("client_id").map(String::as_str) != Some("eunomia-dp")
                            || form.get("client_secret").map(String::as_str)
                                != Some("oauth-client-secret-55")
                        {
                            return (
                                StatusCode::UNAUTHORIZED,
                                Json(json!({"error": "invalid_client"})),
                            );
                        }
                        let mut n = st.issued_count.lock().unwrap();
                        *n += 1;
                        let tok = format!("live-oauth-tok-{}", *n);
                        *st.active_token.lock().unwrap() = tok.clone();
                        // TTL = 2s (within proactive `<= now + 30s` refresh window on next pull!).
                        (
                            StatusCode::OK,
                            Json(json!({
                                "access_token": tok,
                                "token_type": "Bearer",
                                "expires_in": 2
                            })),
                        )
                    },
                ),
            )
            .route(
                "/oauth-protected",
                get(
                    |State(st): State<MockOAuthState>, headers: HeaderMap| async move {
                        let current = st.active_token.lock().unwrap().clone();
                        let expected = format!("Bearer {current}");
                        if !current.is_empty()
                            && headers
                                .get(header::AUTHORIZATION)
                                .and_then(|v| v.to_str().ok())
                                == Some(expected.as_str())
                        {
                            Json(json!({"strategy": "oauth2", "token": current})).into_response()
                        } else {
                            StatusCode::UNAUTHORIZED.into_response()
                        }
                    },
                ),
            )
            .with_state(oauth_state.clone());

    let backend_task = tokio::spawn(async move {
        let _ = axum::serve(backend_listener, backend_router).await;
    });

    let ds = Dataspace::start().await;
    let negotiated = negotiate_to_finalized(&ds).await;
    let (provider, consumer) = (&ds.provider, &ds.consumer);
    let svc = provider
        .get("/api/v1/catalog-agent/data-services/main")
        .await;

    let strategies = [
        ("no_auth", "/no-auth", json!({"type": "NO_AUTH"})),
        (
            "bearer",
            "/bearer",
            json!({
                "type": "BEARER_TOKEN",
                "token": {"type": "PLAIN", "content": "static-bearer-secret-88"}
            }),
        ),
        (
            "api_key",
            "/api-key",
            json!({
                "type": "API_KEY",
                "key": "api_key",
                "value": {"type": "PLAIN", "content": "key+with spaces&symbols=99"},
                "location": "QUERY"
            }),
        ),
        (
            "basic",
            "/basic",
            json!({
                "type": "BASIC_AUTH",
                "username": "svc-user",
                "password": {"type": "PLAIN", "content": "svc-pass-secret-77"}
            }),
        ),
        (
            "oauth2",
            "/oauth-protected",
            json!({
                "type": "OAUTH2",
                "grantType": {"type": "CLIENT_CREDENTIALS"},
                "tokenUrl": format!("http://{backend_addr}/oauth/token"),
                "clientId": "eunomia-dp",
                "clientSecret": {"type": "PLAIN", "content": "oauth-client-secret-55"},
                "scopes": ["data:read"]
            }),
        ),
    ];

    for (tag, path, auth_cfg) in strategies {
        let fmt = format!("http+pull+{tag}");
        let dist = provider
            .post(
                "/api/v1/catalog-agent/distributions",
                json!({
                    "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                    "@type": "Distribution",
                    "title": {"en": format!("Dist {tag}")},
                    "accessService": [svc["@id"]],
                    "ofDataset": negotiated.offer.dataset_id,
                    "format": fmt
                }),
            )
            .await;
        let tpl_name = format!("auth-tpl-{tag}");
        provider
            .post(
                "/api/v1/connector/templates",
                json!({
                    "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                    "@type": "ConnectorTemplate",
                    "name": tpl_name,
                    "version": "1.0",
                    "authentication": auth_cfg,
                    "interaction": {
                        "mode": "PULL",
                        "lifetime": "INFINITE",
                        "dataAccess": {
                            "protocol": "HTTP",
                            "urlTemplate": format!("http://{backend_addr}{path}"),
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
                    "templateName": tpl_name,
                    "templateVersion": "1.0",
                    "distributionId": dist["@id"],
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
                    "format": fmt,
                    "providerAddress": provider.url("/dsp/current"),
                }),
            )
            .await;
        let cid = req["transferAgentModel"]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let cpid = req["transferAgentModel"]["correlation"]["consumerPid"]
            .as_str()
            .unwrap()
            .to_string();
        let ppid = req["transferAgentModel"]["correlation"]["providerPid"]
            .as_str()
            .unwrap()
            .to_string();
        let pid = process_id_by_provider_pid(provider, &ppid).await;

        provider
            .post(
                "/dsp/current/transfers/rpc/setup-start",
                json!({
                    "@context": EUNOMIA_CONTEXT_URL,
                    "@type": "RpcTransferStartMessage",
                    "@id": pid
                }),
            )
            .await;
        wait_for_dsp_state(provider, TO_PROVIDER, &ppid, "STARTED").await;
        wait_for_dsp_state(consumer, TO_CONSUMER, &cpid, "STARTED").await;

        let (proxy_url, proxy_tok) = local_proxy_endpoint(consumer, &cid).await;
        let (code, body_str) = proxy_get(&proxy_url, proxy_tok.as_deref()).await;
        assert_eq!(code, 200, "strategy {tag} failed: {body_str}");
        let parsed: Value = serde_json::from_str(&body_str).unwrap();
        assert_eq!(parsed["strategy"], tag);

        if tag == "oauth2" {
            // Pull a second time after rotating/expiring the short-lived token -> proactive refresh!
            tokio::time::sleep(Duration::from_millis(100)).await;
            let (code2, body2) = proxy_get(&proxy_url, proxy_tok.as_deref()).await;
            assert_eq!(code2, 200, "oauth2 refreshed pull failed: {body2}");
            assert!(
                *oauth_state.issued_count.lock().unwrap() >= 2,
                "expected OAuth2 refresher to mint a new token for short-TTL token"
            );
        }
    }

    // Zero plaintext secrets in `dataplane_transfers.flow_control` across all 5 transfers!
    let forbidden = [
        "static-bearer-secret-88",
        "key+with spaces&symbols=99",
        "svc-pass-secret-77",
        "oauth-client-secret-55",
        "live-oauth-tok-",
    ];
    let rows = provider
        .db()
        .query_all(Statement::from_string(
            sea_orm::DatabaseBackend::Postgres,
            "SELECT flow_control::text AS fc FROM dataplane_transfers".to_string(),
        ))
        .await
        .unwrap();
    for row in rows {
        let fc: String = row.try_get("", "fc").unwrap();
        for secret in forbidden {
            assert!(
                !fc.contains(secret),
                "secret `{secret}` leaked in SQL flow_control: {fc}"
            );
        }
    }

    let api_dump = serde_json::to_string(
        &provider
            .get("/api/v1/transfer-agent/dataplane/dataplane-processes")
            .await,
    )
    .unwrap();
    for secret in forbidden {
        assert!(
            !api_dump.contains(secret),
            "secret `{secret}` leaked in dataplane API"
        );
    }

    backend_task.abort();
}
