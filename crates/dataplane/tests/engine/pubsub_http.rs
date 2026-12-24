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

//! Regression tests for BUG-1 (`flow_control.subscription` persistence across restarts)
//! and BUG-4 (`HttpPubSubscriber` vault resolution, ApiKey/headers, and `?ingress_token=`).

use crate::support::settings::{settings, transfer_config_fixture};
use axum::extract::{OriginalUri, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, post};
use axum::{Json, Router};
use connector_api::entities::parameters::TemplateMapString;
use connector_api::{
    ApiKeyLocation, AuthenticationConfig, ConnectorInstanceDto, ConnectorMetadata, HttpSpec,
    InteractionConfig, KeystoreLookup, MockConnectorInstanceFacadeTrait, ProtocolSpec,
    PushLifecycle, SecretSource, SecretString, TemplateVecString,
};
use dataplane::config::{DataplaneSettings, ProxyConfig};
use dataplane::data::sea_orm::orm::dataplane_transfers;
use dataplane::engine::dataplane_drivers::pubsub::http::HttpPubSubscriber;
use dataplane::engine::dataplane_drivers::DriverPubSubTrait;
use dataplane::engine::dataplane_manager::dataplane_commands::{
    DataplaneCommand, DataplaneContinuation, DataplaneInitCommandDirection,
    DataplaneInitCommandTypes,
};
use dataplane::engine::dataplane_manager::dataplane_context::DataplaneContext;
use dataplane::engine::dataplane_manager::dataplane_driver_factory::DataplaneDriverFactory;
use dataplane::engine::dataplane_manager::dataplane_manager::DataplaneManager;
use dataplane::engine::dataplane_manager::dataplane_runtime::{
    DataplaneRuntime, ResolvedAuthCredentials,
};
use dataplane::entities::dataplane_transfers::{
    DataplaneTransferDto, InteractionMode, TransferRole, TransferState,
};
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use dataplane::DataplaneAddress;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;
use urn::Urn;

#[derive(Clone, Default)]
struct WebhookBackendState {
    subscribe_uri: Arc<Mutex<String>>,
    subscribe_headers: Arc<Mutex<HashMap<String, String>>>,
    subscribe_body: Arc<Mutex<Value>>,
    unsubscribed_id: Arc<Mutex<Option<String>>>,
    subscribe_hits: Arc<AtomicUsize>,
    unsubscribe_hits: Arc<AtomicUsize>,
}

async fn spawn_webhook_backend() -> (String, WebhookBackendState) {
    let state = WebhookBackendState::default();
    let app = Router::new()
        .route(
            "/hooks",
            post(
                |State(st): State<WebhookBackendState>,
                 OriginalUri(uri): OriginalUri,
                 headers: HeaderMap,
                 Json(body): Json<Value>| async move {
                    st.subscribe_hits.fetch_add(1, Ordering::SeqCst);
                    *st.subscribe_uri.lock().unwrap() = uri.to_string();
                    let map = headers
                        .iter()
                        .filter_map(|(k, v)| {
                            v.to_str()
                                .ok()
                                .map(|val| (k.as_str().to_string(), val.to_string()))
                        })
                        .collect();
                    *st.subscribe_headers.lock().unwrap() = map;
                    *st.subscribe_body.lock().unwrap() = body;
                    (StatusCode::CREATED, Json(json!({ "id": "sub-99" })))
                },
            ),
        )
        .route(
            "/hooks/{id}",
            delete(
                |State(st): State<WebhookBackendState>, Path(id): Path<String>| async move {
                    st.unsubscribe_hits.fetch_add(1, Ordering::SeqCst);
                    *st.unsubscribed_id.lock().unwrap() = Some(id);
                    StatusCode::NO_CONTENT
                },
            ),
        )
        .with_state(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), state)
}

struct StubKeystoreLookup;

#[async_trait::async_trait]
impl KeystoreLookup for StubKeystoreLookup {
    async fn get_parameter(&self, _user_id: &str, _key: &str) -> Option<Value> {
        None
    }

    async fn get_secret(&self, _user_id: &str, key: &str) -> Option<Value> {
        if key == "/runtime/urn:dataplane-transfer:push-1/oauth_access_token" {
            Some(json!("resolved-vault-oauth-token"))
        } else {
            None
        }
    }
}

#[tokio::test]
async fn set_subscribing_persists_subscription_and_unsubscribe_resolves_runtime_json() {
    let (base_url, backend) = spawn_webhook_backend().await;
    let tp_urn = Urn::from_str("urn:transfer-process:push-1").unwrap();
    let conn_urn = Urn::from_str("urn:connector-instance:push-1").unwrap();

    let mut headers_map = HashMap::new();
    headers_map.insert("x-custom-source".to_string(), "ecostars".to_string());

    let connector = ConnectorInstanceDto {
        id: conn_urn.clone(),
        user_id: "tenant-1".to_string(),
        metadata: ConnectorMetadata {
            name: Some("webhook-push".to_string()),
            author: None,
            description: None,
            version: Some("1.0".to_string()),
            created_at: None,
        },
        authentication_config: AuthenticationConfig::ApiKey {
            key: "api_key".to_string(),
            value: SecretString {
                source: SecretSource::Plain("hook-secret-123".to_string()),
            },
            location: ApiKeyLocation::Query,
        },
        interaction: InteractionConfig::Push(PushLifecycle {
            lifetime: Default::default(),
            max_retries: None,
            policy_cache_ttl_secs: None,
            subscribe: ProtocolSpec::Http(HttpSpec {
                url_template: format!("{base_url}/hooks"),
                method: TemplateVecString::Value(vec!["POST".to_string()]),
                headers: Some(TemplateMapString::Value(headers_map)),
                body_template: Some(
                    r#"{"callback":"http://provider.local{{__RUNTIME_INGRESS__}}"}"#.to_string(),
                ),
            }),
            unsubscribe: Some(ProtocolSpec::Http(HttpSpec {
                url_template: format!(
                    "{base_url}/hooks/{{{{__RUNTIME_JSON_{{.subscription.id}}__}}}}"
                ),
                method: TemplateVecString::Value(vec!["DELETE".to_string()]),
                headers: None,
                body_template: None,
            })),
        }),
        distribution_id: Urn::from_str("urn:distribution:push-1").unwrap(),
    };

    // Shared in-memory transfer row simulating DB persistence across commands & restarts.
    let persisted = Arc::new(Mutex::new(DataplaneTransferDto {
        inner: dataplane_transfers::Model {
            user_id: "tenant-1".to_string(),
            user_role: ymir_core::types::access::RolePath::root(),
            visibility: ymir_core::types::access::Visibility::Private,
            id: "urn:dataplane-transfer:push-1".to_string(),
            transfer_process_id: tp_urn.to_string(),
            role: TransferRole::Provider,
            interaction_mode: InteractionMode::Push,
            state: TransferState::Init,
            connector_instance_id: Some(conn_urn.to_string()),
            ingress_config: json!("NoOp"),
            egress_config: json!("NoOp"),
            flow_control: None,
            created_at: chrono::Utc::now().into(),
            updated_at: None,
        },
        fields: Default::default(),
        logs: vec![],
    }));

    let mut svc = MockDataplaneTransferServiceTrait::new();
    let p_create = persisted.clone();
    svc.expect_create()
        .returning(move |_, _| Ok(p_create.lock().unwrap().clone()));
    let p_get = persisted.clone();
    svc.expect_get_by_process_id()
        .returning(move |_, _| Ok(p_get.lock().unwrap().clone()));
    let p_edit = persisted.clone();
    svc.expect_edit().returning(move |_, _, edit| {
        let mut guard = p_edit.lock().unwrap();
        if let Some(st) = &edit.state {
            guard.inner.state = st.clone();
        }
        if let Some(ing) = &edit.ingress_config {
            guard.inner.ingress_config = ing.clone();
        }
        if let Some(eg) = &edit.egress_config {
            guard.inner.egress_config = eg.clone();
        }
        if let Some(fc) = &edit.flow_control {
            guard.inner.flow_control = Some(fc.clone());
        }
        Ok(guard.clone())
    });

    let mut conn_facade = MockConnectorInstanceFacadeTrait::new();
    let conn_clone = connector.clone();
    conn_facade
        .expect_get_instance_by_id()
        .returning(move |_| Ok(Some(conn_clone.clone())));

    let factory =
        Arc::new(DataplaneDriverFactory::new().with_keystore(Arc::new(StubKeystoreLookup)));
    let manager = DataplaneManager::new(
        Arc::new(svc),
        Arc::new(conn_facade),
        transfer_config_allowing_local(),
    )
    .with_driver_factory(factory);

    // 1. SetInit -> Ready (provisions HttpListener with per-transfer ingress token + ApiKey auth)
    manager
        .execute_command(DataplaneCommand::SetInit(
            DataplaneInitCommandTypes::AsProvider {
                owner: common_test_utils::scopes::TestUsers::owner("tenant-1"),
                transfer_process_id: tp_urn.clone(),
                connector_instance: connector,
                direction: DataplaneInitCommandDirection::Push {
                    data_address: Some(DataplaneAddress {
                        endpoint_type: "HTTP".to_string(),
                        endpoint: "http://consumer.local/sink".to_string(),
                        authorization_type: Some("Bearer".to_string()),
                        authorization: Some("sink-tok".to_string()),
                    }),
                },
            },
        ))
        .await
        .unwrap();

    // 2. SetSubscribing (rehydrated from persisted row) -> calls POST /hooks, saves subscription in flow_control!
    manager
        .execute_command(DataplaneCommand::SetSubscribing(
            DataplaneContinuation::new(tp_urn.clone()),
        ))
        .await
        .unwrap();

    {
        let stored = persisted.lock().unwrap();
        assert_eq!(stored.inner.state, TransferState::Started);
        let rt: DataplaneRuntime = serde_json::from_value(
            stored
                .inner
                .flow_control
                .clone()
                .expect("flow_control saved"),
        )
        .expect("valid DataplaneRuntime");
        assert_eq!(
            rt.subscription,
            json!({ "id": "sub-99" }),
            "BUG-1 fix: subscription response must be persisted in flow_control on SetStarted"
        );
    }

    // Check BUG-4 + AP-1.6 artifacts received by backend on subscribe:
    assert_eq!(
        *backend.subscribe_uri.lock().unwrap(),
        "/hooks?api_key=hook-secret-123"
    );
    assert_eq!(
        backend
            .subscribe_headers
            .lock()
            .unwrap()
            .get("x-custom-source")
            .map(String::as_str),
        Some("ecostars")
    );
    let callback_str = backend.subscribe_body.lock().unwrap()["callback"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(
        callback_str.contains("/dataplane/proxy/urn:dataplane-transfer:push-1?ingress_token="),
        "callback URL should embed per-transfer ingress_token: {callback_str}"
    );

    // Simulate vaulted OAuth2 placeholder in flow_control before unsubscribe to verify BUG-4 vault lookup:
    {
        let mut guard = persisted.lock().unwrap();
        let rt = DataplaneRuntime {
            auth: ResolvedAuthCredentials::OAuth2 {
                access_token:
                    "{{__RUNTIME_SECRET_{/runtime/urn:dataplane-transfer:push-1/oauth_access_token}__}}"
                        .to_string(),
                token_type: "Bearer".to_string(),
                expires_at: None,
                refresh_token: None,
            },
            subscription: json!({ "id": "sub-99" }),
            unsubscription: Value::Null,
            delivery_policy: Default::default(),
        };
        guard.inner.flow_control = Some(serde_json::to_value(rt).unwrap());
    }

    // 3. SetUnsubscribing (rehydrated from persisted row) -> resolves {{__RUNTIME_JSON_{.subscription.id}__}} -> sub-99!
    manager
        .execute_command(DataplaneCommand::SetUnsubscribing(
            DataplaneContinuation::new(tp_urn),
        ))
        .await
        .unwrap();

    assert_eq!(
        backend.unsubscribed_id.lock().unwrap().as_deref(),
        Some("sub-99"),
        "unsubscribe must resolve {{__RUNTIME_JSON_{{.subscription.id}}__}} from persisted flow_control"
    );
    assert_eq!(
        persisted.lock().unwrap().inner.state,
        TransferState::Stopped
    );
}

async fn build_http_pubsub_context(
    connector: ConnectorInstanceDto,
    subscription: Value,
) -> DataplaneContext {
    let tp_urn = Urn::from_str("urn:transfer-process:push-hardening").unwrap();
    let tp_urn_str = tp_urn.to_string();
    let conn_id = connector.id.to_string();
    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_create().returning(move |_, _| {
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
                id: "urn:dataplane-transfer:push-hardening".to_string(),
                transfer_process_id: tp_urn_str.clone(),
                role: TransferRole::Provider,
                interaction_mode: InteractionMode::Push,
                state: TransferState::Started,
                connector_instance_id: Some(conn_id.clone()),
                ingress_config: json!("NoOp"),
                egress_config: json!("NoOp"),
                flow_control: None,
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });

    let mut ctx = DataplaneContext::from_init(
        Arc::new(svc),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_allowing_local(),
        DataplaneInitCommandTypes::AsProvider {
            owner: common_test_utils::scopes::TestUsers::owner("tenant-1"),
            transfer_process_id: tp_urn,
            connector_instance: connector,
            direction: DataplaneInitCommandDirection::Push { data_address: None },
        },
    )
    .await
    .unwrap();
    ctx.set_runtime(DataplaneRuntime {
        subscription,
        ..Default::default()
    });
    ctx
}

fn push_connector_with_specs(
    subscribe: HttpSpec,
    unsubscribe: Option<HttpSpec>,
) -> ConnectorInstanceDto {
    ConnectorInstanceDto {
        id: Urn::from_str("urn:connector-instance:push-hardening").unwrap(),
        user_id: "tenant-1".to_string(),
        metadata: ConnectorMetadata {
            name: Some("webhook-hardening".to_string()),
            author: None,
            description: None,
            version: Some("1.0".to_string()),
            created_at: None,
        },
        authentication_config: AuthenticationConfig::NoAuth,
        interaction: InteractionConfig::Push(PushLifecycle {
            lifetime: Default::default(),
            max_retries: None,
            policy_cache_ttl_secs: None,
            subscribe: ProtocolSpec::Http(subscribe),
            unsubscribe: unsubscribe.map(ProtocolSpec::Http),
        }),
        distribution_id: Urn::from_str("urn:distribution:push-hardening").unwrap(),
    }
}

/// Unsubscribe fails fast without issuing HTTP when `.subscription.id` is missing or null.
#[tokio::test]
async fn unsubscribe_fails_fast_with_unresolved_placeholder_when_subscription_id_missing_or_null() {
    let (base_url, backend) = spawn_webhook_backend().await;
    let connector = push_connector_with_specs(
        HttpSpec {
            url_template: format!("{base_url}/hooks"),
            method: TemplateVecString::Value(vec!["POST".to_string()]),
            headers: None,
            body_template: Some(r#"{"cb":"http://provider.local{{__RUNTIME_INGRESS__}}"}"#.into()),
        },
        Some(HttpSpec {
            url_template: format!("{base_url}/hooks/{{{{__RUNTIME_JSON_{{.subscription.id}}__}}}}"),
            method: TemplateVecString::Value(vec!["DELETE".to_string()]),
            headers: None,
            body_template: None,
        }),
    );
    let subscriber = HttpPubSubscriber::new(None);

    // Phase 1: subscribe still succeeds even though unsubscribe carries RUNTIME_JSON.
    let sub_ctx = build_http_pubsub_context(connector.clone(), Value::Null).await;
    subscriber
        .subscribe(&sub_ctx)
        .await
        .expect("subscribe must tolerate unresolved unsubscribe placeholder");
    assert_eq!(backend.subscribe_hits.load(Ordering::SeqCst), 1);

    // Phase 2: unsubscribe with missing or explicit null `.subscription.id` fails fast before HTTP.
    for bad_subscription in [json!({}), json!({ "id": null })] {
        let unsub_ctx = build_http_pubsub_context(connector.clone(), bad_subscription).await;
        let err = subscriber
            .unsubscribe(&unsub_ctx)
            .await
            .expect_err("unsubscribe must fail when RUNTIME_JSON placeholder remains unresolved");
        let msg = err.reason();
        assert!(
            msg.contains("Unresolved runtime placeholder")
                && msg.contains("unsubscribe.urlTemplate")
                && msg.contains("{{__RUNTIME_JSON_{.subscription.id}__}}"),
            "unexpected error reason: {msg}"
        );
    }
    assert_eq!(
        backend.unsubscribe_hits.load(Ordering::SeqCst),
        0,
        "no outbound HTTP DELETE may fire when placeholders remain unresolved"
    );
}

/// Subscribe fails fast with InvalidBodyTemplate when bodyTemplate is not valid JSON.
#[tokio::test]
async fn subscribe_fails_fast_with_invalid_body_template_on_malformed_json() {
    let (base_url, backend) = spawn_webhook_backend().await;
    let connector = push_connector_with_specs(
        HttpSpec {
            url_template: format!("{base_url}/hooks"),
            method: TemplateVecString::Value(vec!["POST".to_string()]),
            headers: None,
            body_template: Some(r#"{"callback": not-valid-json"#.to_string()),
        },
        None,
    );
    let subscriber = HttpPubSubscriber::new(None);
    let ctx = build_http_pubsub_context(connector, Value::Null).await;

    let err = subscriber
        .subscribe(&ctx)
        .await
        .expect_err("malformed JSON bodyTemplate must fail fast");
    assert!(
        err.reason()
            .contains("Invalid bodyTemplate for 'subscribe'"),
        "unexpected error reason: {}",
        err.reason()
    );
    assert_eq!(backend.subscribe_hits.load(Ordering::SeqCst), 0);
}

/// Subscribe fails fast with InvalidRequestUrl and redacts sensitive tokens from the error URL.
#[tokio::test]
async fn subscribe_fails_fast_with_invalid_request_url_and_redacts_secrets() {
    let connector = push_connector_with_specs(
        HttpSpec {
            url_template: "ftp://backend.example.com/hooks?token=super-secret-tok".to_string(),
            method: TemplateVecString::Value(vec!["POST".to_string()]),
            headers: None,
            body_template: None,
        },
        None,
    );
    let subscriber = HttpPubSubscriber::new(None);
    let ctx = build_http_pubsub_context(connector, Value::Null).await;

    let err = subscriber
        .subscribe(&ctx)
        .await
        .expect_err("non-HTTP(S) URL must fail fast");
    let msg = err.reason();
    assert!(
        msg.contains("Invalid request URL for 'subscribe'"),
        "unexpected error reason: {msg}"
    );
    assert!(
        !msg.contains("super-secret-tok"),
        "secret token must be redacted from InvalidRequestUrl error: {msg}"
    );
}

fn transfer_config_allowing_local() -> Arc<DataplaneSettings> {
    settings(ProxyConfig {
        allow_private_egress: true,
        ..ProxyConfig::default()
    })
}

/// Subscribe blocks private, loopback, and metadata targets by default when private egress is off.
#[tokio::test]
async fn subscribe_blocks_loopback_and_metadata_ssrf_when_private_egress_disabled() {
    let (base_url, backend) = spawn_webhook_backend().await;
    let connector = push_connector_with_specs(
        HttpSpec {
            url_template: format!("{base_url}/hooks"),
            method: TemplateVecString::Value(vec!["POST".to_string()]),
            headers: None,
            body_template: Some(r#"{"cb":"ok"}"#.into()),
        },
        None,
    );
    let tp_urn = Urn::from_str("urn:transfer-process:push-ssrf").unwrap();
    let tp_urn_str = tp_urn.to_string();
    let conn_id = connector.id.to_string();
    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_create().returning(move |_, _| {
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
                id: "urn:dataplane-transfer:push-ssrf".to_string(),
                transfer_process_id: tp_urn_str.clone(),
                role: TransferRole::Provider,
                interaction_mode: InteractionMode::Push,
                state: TransferState::Started,
                connector_instance_id: Some(conn_id.clone()),
                ingress_config: json!("NoOp"),
                egress_config: json!("NoOp"),
                flow_control: None,
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });
    let ctx = DataplaneContext::from_init(
        Arc::new(svc),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
        DataplaneInitCommandTypes::AsProvider {
            owner: common_test_utils::scopes::TestUsers::owner("tenant-1"),
            transfer_process_id: tp_urn,
            connector_instance: connector,
            direction: DataplaneInitCommandDirection::Push { data_address: None },
        },
    )
    .await
    .unwrap();

    let err = HttpPubSubscriber::new(None)
        .subscribe(&ctx)
        .await
        .expect_err(
            "loopback webhook target must be blocked when proxy_allow_private_egress=false",
        );
    assert!(err.reason().contains("blocked"), "{}", err.reason());
    assert_eq!(backend.subscribe_hits.load(Ordering::SeqCst), 0);
}

/// Non-JSON `Content-Type` (`text/plain`) is preserved verbatim on `POST`, and `DELETE` sends a body when configured.
#[tokio::test]
async fn pubsub_preserves_non_json_post_body_and_sends_delete_body() {
    use axum::body::Bytes;
    use axum::routing::post;

    let captured = Arc::new(std::sync::Mutex::new(Vec::<(String, String, String)>::new()));
    let cap_sub = captured.clone();
    let cap_unsub = captured.clone();
    let app = axum::Router::new().route(
        "/raw-hooks",
        post(move |headers: axum::http::HeaderMap, body: Bytes| {
            let cap = cap_sub.clone();
            async move {
                let ct = headers
                    .get(axum::http::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_string();
                cap.lock().unwrap().push((
                    "POST".to_string(),
                    ct,
                    String::from_utf8_lossy(&body).into_owned(),
                ));
                axum::Json(json!({"id": "sub-raw-1"}))
            }
        })
        .delete(move |headers: axum::http::HeaderMap, body: Bytes| {
            let cap = cap_unsub.clone();
            async move {
                let ct = headers
                    .get(axum::http::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default()
                    .to_string();
                cap.lock().unwrap().push((
                    "DELETE".to_string(),
                    ct,
                    String::from_utf8_lossy(&body).into_owned(),
                ));
                axum::http::StatusCode::NO_CONTENT
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let url = format!("http://{addr}/raw-hooks");

    let connector = push_connector_with_specs(
        HttpSpec {
            url_template: url.clone(),
            method: TemplateVecString::Value(vec!["POST".to_string()]),
            headers: Some(
                connector_api::entities::parameters::TemplateMapString::Value(
                    std::collections::HashMap::from([(
                        "Content-Type".to_string(),
                        "text/plain; charset=utf-8".to_string(),
                    )]),
                ),
            ),
            body_template: Some("topic=readings&mode=push".to_string()),
        },
        Some(HttpSpec {
            url_template: url,
            method: TemplateVecString::Value(vec!["DELETE".to_string()]),
            headers: Some(
                connector_api::entities::parameters::TemplateMapString::Value(
                    std::collections::HashMap::from([(
                        "Content-Type".to_string(),
                        "application/json".to_string(),
                    )]),
                ),
            ),
            body_template: Some(r#"{"reason":"done"}"#.to_string()),
        }),
    );

    let tp_urn = Urn::from_str("urn:transfer-process:push-raw-del").unwrap();
    let tp_urn_str = tp_urn.to_string();
    let conn_id = connector.id.to_string();
    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_create().returning(move |_, _| {
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
                id: "urn:dataplane-transfer:push-raw-del".to_string(),
                transfer_process_id: tp_urn_str.clone(),
                role: TransferRole::Provider,
                interaction_mode: InteractionMode::Push,
                state: TransferState::Started,
                connector_instance_id: Some(conn_id.clone()),
                ingress_config: json!("NoOp"),
                egress_config: json!("NoOp"),
                flow_control: None,
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });

    let ctx = DataplaneContext::from_init(
        Arc::new(svc),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_allowing_local(),
        DataplaneInitCommandTypes::AsProvider {
            owner: common_test_utils::scopes::TestUsers::owner("tenant-1"),
            transfer_process_id: tp_urn,
            connector_instance: connector,
            direction: DataplaneInitCommandDirection::Push { data_address: None },
        },
    )
    .await
    .unwrap();

    let sub = HttpPubSubscriber::new(None);
    let subscribed = sub.subscribe(&ctx).await.unwrap();
    let _ = sub.unsubscribe(&subscribed).await.unwrap();

    let calls = captured.lock().unwrap().clone();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, "POST");
    assert_eq!(calls[0].1, "text/plain; charset=utf-8");
    assert_eq!(calls[0].2, "topic=readings&mode=push");
    assert_eq!(calls[1].0, "DELETE");
    assert!(calls[1].1.starts_with("application/json"));
    assert_eq!(calls[1].2, r#"{"reason":"done"}"#);
}
