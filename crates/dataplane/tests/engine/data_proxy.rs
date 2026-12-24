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

//! Security, credential-isolation, and redaction tests for `HttpDataProxy`.

use axum::body::{Body, Bytes};
use axum::extract::{OriginalUri, State};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::any;
use axum::Router;
use connector_api::{ApiKeyLocation, TransferLifetime};
use dataplane::data::factory_trait::MockDataplaneRepoTrait;
use dataplane::data::repo::transfer_event::MockTransferEventRepo;
use dataplane::data::sea_orm::orm::{dataplane_transfers, transfer_event};
use dataplane::engine::dataplane_manager::dataplane_proxy::{
    DataplaneProxyEgress, DataplaneProxyIngress,
};
use dataplane::engine::dataplane_manager::dataplane_runtime::{
    DataplaneRuntime, DeliveryPolicy, ResolvedAuthCredentials,
};
use dataplane::entities::dataplane_transfers::{
    DataplaneTransferDto, InteractionMode, TransferRole, TransferState,
};
use dataplane::proxy::{DataAccessGate, HttpDataProxy, MockTransferPolicyPortTrait};
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use dataplane::DataplaneSignalSender;
use dataplane_api::entities::DataplaneSignal;
use events::{DeliveryClass, EventCategory, EventEnvelope, EventOutcome, EventSinkTrait};
use futures_util::stream;
use http_body_util::BodyExt;
use policy_api::odrl::OdrlConstraint;
use policy_api::services::credentials::CredentialSource;
use reqwest::dns::Resolve;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tower::ServiceExt;
use urn::Urn;
use ymir_client::{DnsSafetyError, HostDnsLookup, SsrfSafeDnsResolver};
use ymir_core::errors::Errors;

use crate::support::gates::{frozen, gate_over, gate_with_window};

const DP_ID: &str = "urn:dataplane-transfer:proxy-sec-1";
const TEST_CAP_TOKEN: &str = "test-ingress-cap-token";

fn authed_ingress() -> DataplaneProxyIngress {
    DataplaneProxyIngress::HttpListener {
        path: format!("/dataplane/proxy/{DP_ID}"),
        token_type: Some("Bearer".to_string()),
        token: Some(TEST_CAP_TOKEN.to_string()),
    }
}

#[derive(Clone, Default)]
struct CapturedUpstream {
    uri: Arc<Mutex<String>>,
    auth_header: Arc<Mutex<Option<String>>>,
}

async fn spawn_upstream() -> (String, CapturedUpstream) {
    let captured = CapturedUpstream::default();
    let app = Router::new()
        .route(
            "/{*rest}",
            any(
                |State(cap): State<CapturedUpstream>,
                 OriginalUri(uri): OriginalUri,
                 headers: HeaderMap| async move {
                    *cap.uri.lock().unwrap() = uri.to_string();
                    *cap.auth_header.lock().unwrap() = headers
                        .get("authorization")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    (StatusCode::OK, "ok")
                },
            ),
        )
        .with_state(captured.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}/upstream"), captured)
}

fn build_transfer_dto(
    role: TransferRole,
    mode: InteractionMode,
    ingress: DataplaneProxyIngress,
    egress: DataplaneProxyEgress,
    runtime: Option<DataplaneRuntime>,
) -> DataplaneTransferDto {
    DataplaneTransferDto {
        inner: dataplane_transfers::Model {
            user_id: "tenant-1".to_string(),
            user_role: ymir_core::types::access::RolePath::root(),
            visibility: ymir_core::types::access::Visibility::Private,
            id: DP_ID.to_string(),
            transfer_process_id: "urn:transfer-process:proxy-sec-1".to_string(),
            role,
            interaction_mode: mode,
            state: TransferState::Started,
            connector_instance_id: Some("urn:connector:1".to_string()),
            ingress_config: serde_json::to_value(ingress).unwrap(),
            egress_config: serde_json::to_value(egress).unwrap(),
            flow_control: runtime.map(|rt| serde_json::to_value(rt).unwrap()),
            created_at: chrono::Utc::now().into(),
            updated_at: None,
        },
        fields: Default::default(),
        logs: vec![],
    }
}

fn mock_repo_recording_events(
    recorded: Arc<Mutex<Vec<transfer_event::NewTransferEvent>>>,
) -> Arc<MockDataplaneRepoTrait> {
    let mut repo = MockDataplaneRepoTrait::new();
    repo.expect_get_transfer_events_repo().returning(move || {
        let recorded = recorded.clone();
        let mut events_repo = MockTransferEventRepo::new();
        events_repo
            .expect_create_transfer_event()
            .returning(move |ev| {
                recorded.lock().unwrap().push(ev.clone());
                Ok(transfer_event::Model {
                    id: "urn:transfer-event:1".to_string(),
                    user_id: ev.owner.user_id.clone(),
                    user_role: ev.owner.role.clone(),
                    visibility: ev.owner.visibility.clone(),
                    transfer_id: ev.transfer_id.clone(),
                    level: ev.level.clone(),
                    component: ev.component.clone(),
                    message: ev.message.clone(),
                    data: ev.data.clone(),
                    created_at: chrono::Utc::now().into(),
                })
            });
        Arc::new(events_repo)
    });
    Arc::new(repo)
}

#[tokio::test]
async fn rejects_missing_and_invalid_ingress_token_with_401_and_403() {
    let dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        DataplaneProxyIngress::HttpListener {
            path: "/dataplane/proxy/urn:dataplane-transfer:proxy-sec-1".to_string(),
            token_type: Some("Bearer".to_string()),
            token: Some("expected-secret-token".to_string()),
        },
        DataplaneProxyEgress::HttpProxy {
            path: "http://127.0.0.1:9/api".to_string(),
            token_type: None,
            token: None,
        },
        None,
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    let dto_clone = dto.clone();
    svc.expect_get_one()
        .returning(move |_, _| Ok(dto_clone.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .router();

    // 1. Missing token -> 401 Unauthorized
    let res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}/items"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // 2. Wrong Bearer token -> 403 Forbidden
    let res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}/items"))
                .header("Authorization", "Bearer wrong-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 3. Wrong query ingress_token -> 403 Forbidden
    let res = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}/items?ingress_token=wrong"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn accepts_bearer_and_query_ingress_token_and_strips_query_token_upstream() {
    let (upstream_url, captured) = spawn_upstream().await;
    let dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        DataplaneProxyIngress::HttpListener {
            path: format!("/dataplane/proxy/{DP_ID}"),
            token_type: Some("Bearer".to_string()),
            token: Some("cap-tok-123".to_string()),
        },
        DataplaneProxyEgress::HttpProxy {
            path: upstream_url,
            token_type: None,
            token: None,
        },
        Some(DataplaneRuntime {
            auth: ResolvedAuthCredentials::BearerToken {
                token: "backend-secret".to_string(),
            },
            subscription: Value::Null,
            unsubscription: Value::Null,
            delivery_policy: Default::default(),
        }),
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .router();

    // Valid query ingress_token + user query param -> ingress_token stripped, backend auth injected
    let res = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}/records?ingress_token=cap-tok-123&page=2"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(*captured.uri.lock().unwrap(), "/upstream/records?page=2");
    assert_eq!(
        captured.auth_header.lock().unwrap().as_deref(),
        Some("Bearer backend-secret")
    );
}

#[tokio::test]
async fn blocks_private_loopback_and_metadata_egress_by_default() {
    for blocked_target in [
        "http://127.0.0.1:8080/internal",
        "http://169.254.169.254/latest/meta-data/",
        "http://10.0.0.5/admin",
        "http://localhost:9000/secret",
        "ftp://93.184.216.34/file",
    ] {
        let dto = build_transfer_dto(
            TransferRole::Provider,
            InteractionMode::Pull,
            authed_ingress(),
            DataplaneProxyEgress::HttpProxy {
                path: blocked_target.to_string(),
                token_type: None,
                token: None,
            },
            None,
        );
        let mut svc = MockDataplaneTransferServiceTrait::new();
        svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
        let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));

        // Default HttpDataProxy::new has allow_private_egress = false!
        let router = HttpDataProxy::new(Arc::new(svc), repo).router();
        let res = router
            .oneshot(
                Request::builder()
                    .uri(format!("/{DP_ID}"))
                    .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::FORBIDDEN,
            "target {blocked_target} should be blocked by anti-SSRF"
        );
    }
}

#[tokio::test]
async fn provider_push_uses_consumer_egress_token_and_never_leaks_provider_backend_auth() {
    let (consumer_sink_url, captured) = spawn_upstream().await;
    let dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Push,
        DataplaneProxyIngress::HttpListener {
            path: format!("/dataplane/proxy/{DP_ID}"),
            token_type: Some("Bearer".to_string()),
            token: Some("provider-webhook-ingress-cap".to_string()),
        },
        DataplaneProxyEgress::HttpProxy {
            path: format!("{consumer_sink_url}/sink"),
            token_type: Some("Bearer".to_string()),
            token: Some("consumer-sink-ingress-token".to_string()),
        },
        Some(DataplaneRuntime {
            auth: ResolvedAuthCredentials::BearerToken {
                token: "PROVIDER-TOP-SECRET-BACKEND-TOKEN".to_string(),
            },
            subscription: json!({"id": "sub-1"}),
            unsubscription: Value::Null,
            delivery_policy: Default::default(),
        }),
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .router();

    let res = router
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!(
                    "/{DP_ID}?ingress_token=provider-webhook-ingress-cap"
                ))
                .body(Body::from(r#"{"event":"temperature","val":21.5}"#))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        captured.auth_header.lock().unwrap().as_deref(),
        Some("Bearer consumer-sink-ingress-token"),
        "Provider+Push must present consumer DataAddress token, never provider runtime.auth"
    );
}

#[tokio::test]
async fn redacts_sensitive_query_params_in_transfer_events() {
    let (upstream_url, _) = spawn_upstream().await;
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: format!("{upstream_url}/query?token=raw-arcgis-secret&format=geojson"),
            token_type: None,
            token: None,
        },
        Some(DataplaneRuntime {
            auth: ResolvedAuthCredentials::ApiKey {
                key: "api_key".to_string(),
                value: "super-secret-key".to_string(),
                location: ApiKeyLocation::Query,
            },
            subscription: Value::Null,
            unsubscription: Value::Null,
            delivery_policy: Default::default(),
        }),
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(recorded.clone());

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .router();

    let res = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let events = recorded.lock().unwrap();
    assert_eq!(events.len(), 1);
    let serialized = serde_json::to_string(&events[0].data).unwrap();
    assert!(
        !serialized.contains("raw-arcgis-secret")
            && !events[0].message.contains("raw-arcgis-secret"),
        "raw query token must be redacted in transfer events: {serialized}"
    );
    assert!(
        !serialized.contains("super-secret-key") && !events[0].message.contains("super-secret-key"),
        "query API key must never appear in transfer events: {serialized}"
    );
}

#[derive(Default)]
struct CaptureSink(Mutex<Vec<EventEnvelope>>);

#[async_trait::async_trait]
impl EventSinkTrait for CaptureSink {
    async fn emit_envelope(&self, envelope: EventEnvelope) -> ymir_core::errors::Outcome<()> {
        self.0.lock().unwrap().push(envelope);
        Ok(())
    }
}

#[tokio::test]
async fn proxy_emits_canonical_policy_decision_obligation_and_data_access_envelopes() {
    let (upstream_url, _) = spawn_upstream().await;
    let mut dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        DataplaneProxyIngress::HttpListener {
            path: "/data".to_string(),
            token_type: Some("Bearer".to_string()),
            token: Some("cap-secret-123".to_string()),
        },
        DataplaneProxyEgress::HttpProxy {
            path: format!("{upstream_url}/items"),
            token_type: None,
            token: None,
        },
        None,
    );
    dto.fields = HashMap::from([
        ("agreementId".to_string(), "urn:agreement:ag-42".to_string()),
        ("datasetId".to_string(), "urn:dataset:ds-7".to_string()),
    ]);

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));
    let sink = Arc::new(CaptureSink::default());

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .with_events(sink.clone())
        .router();

    let denied = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("authorization", "Bearer wrong-cap")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(denied.status(), StatusCode::FORBIDDEN);

    let allowed = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("authorization", "Bearer cap-secret-123")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(allowed.status(), StatusCode::OK);

    let captured = sink.0.lock().unwrap().clone();
    assert!(
        captured.len() >= 5,
        "expected access+deny+permit+obligation+access events, got {}",
        captured.len()
    );
    for env in &captured {
        let json = serde_json::to_string(env).unwrap();
        assert!(!json.contains("cap-secret-123"));
        assert!(!json.contains("wrong-cap"));
        assert_eq!(
            env.correlation.flow_refs.agreement_id.as_deref(),
            Some("urn:agreement:ag-42")
        );
        assert_eq!(
            env.correlation.flow_refs.dataset_id.as_deref(),
            Some("urn:dataset:ds-7")
        );
    }

    assert_eq!(captured[0].event_type, EventCategory::DataAccess);
    assert_eq!(captured[0].delivery_class, DeliveryClass::TelemetryStream);
    assert_eq!(captured[0].outcome, Some(EventOutcome::Denied));
    assert_eq!(captured[1].event_type, EventCategory::UsageControl);
    assert_eq!(captured[1].outcome, Some(EventOutcome::Denied));
    assert_eq!(captured[2].event_type, EventCategory::UsageControl);
    assert_eq!(captured[2].outcome, Some(EventOutcome::Success));
    assert_eq!(
        captured[3].topic.as_str(),
        "usage_control:obligation:executed"
    );
    assert_eq!(captured[4].event_type, EventCategory::DataAccess);
    assert_eq!(captured[4].outcome, Some(EventOutcome::Success));
}

/// SSRF validation blocks private/loopback upstream URLs and persists a warning transfer event.
#[tokio::test]
async fn ssrf_rejection_records_warning_transfer_event_with_reason() {
    let dto = build_transfer_dto(
        TransferRole::Consumer,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: "http://127.0.0.1:1200/dataplane/proxy/urn:dataplane-transfer:upstream-1?ingress_token=secret"
                .to_string(),
            token_type: None,
            token: None,
        },
        None,
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));

    let recorded = Arc::new(Mutex::new(Vec::new()));
    let repo = mock_repo_recording_events(recorded.clone());
    let router = HttpDataProxy::new(Arc::new(svc), repo).router();

    let res = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let events = recorded.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0].level,
        dataplane::data::sea_orm::orm::transfer_event::LogLevel::Warn
    );
    assert!(events[0]
        .message
        .contains("private, loopback, or reserved target IP blocked"));
    assert!(!events[0].message.contains("secret"));
    let data = events[0].data.as_ref().unwrap();
    assert_eq!(data["status"], json!(403));
    assert_eq!(
        data["reason"],
        json!("private, loopback, or reserved target IP blocked")
    );
}

/// Consumer+Pull enforces its own Bearer ingress capability and replaces it with the provider's egress token.
#[tokio::test]
async fn consumer_pull_enforces_ingress_bearer_and_swaps_to_provider_egress_token() {
    let (upstream_url, captured) = spawn_upstream().await;
    let dto = build_transfer_dto(
        TransferRole::Consumer,
        InteractionMode::Pull,
        DataplaneProxyIngress::HttpListener {
            path: format!("/dataplane/proxy/{DP_ID}"),
            token_type: Some("Bearer".to_string()),
            token: Some("consumer-local-cap".to_string()),
        },
        DataplaneProxyEgress::HttpProxy {
            path: format!("{upstream_url}/records"),
            token_type: Some("Bearer".to_string()),
            token: Some("provider-remote-cap".to_string()),
        },
        None,
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .router();

    let missing = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);

    let wrong = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", "Bearer wrong-cap")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(wrong.status(), StatusCode::FORBIDDEN);

    let allowed = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", "Bearer consumer-local-cap")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(allowed.status(), StatusCode::OK);
    assert_eq!(
        captured.auth_header.lock().unwrap().as_deref(),
        Some("Bearer provider-remote-cap")
    );
}

async fn spawn_slow_streaming_upstream() -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let app = Router::new()
        .route(
            "/stream",
            any(|State(hits): State<Arc<AtomicUsize>>| async move {
                hits.fetch_add(1, Ordering::SeqCst);
                let first = stream::once(async {
                    Ok::<Bytes, std::io::Error>(Bytes::from_static(b"partial-chunk-"))
                });
                let tail = stream::pending::<Result<Bytes, std::io::Error>>();
                Body::from_stream(futures_util::StreamExt::chain(first, tail))
            }),
        )
        .with_state(hits.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}/stream"), hits)
}

/// Finite transfer with max_retries=0 emits DATAPLANE_STREAM_ABORTED and blocks retry with 410 when client drops before EOF.
#[tokio::test]
async fn finite_drop_before_eof_with_zero_retries_emits_failed_and_blocks_redownload() {
    let (upstream_url, hits) = spawn_slow_streaming_upstream().await;
    let dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: upstream_url,
            token_type: None,
            token: None,
        },
        Some(DataplaneRuntime {
            auth: ResolvedAuthCredentials::NoAuth,
            subscription: Value::Null,
            unsubscription: Value::Null,
            delivery_policy: DeliveryPolicy {
                lifetime: TransferLifetime::Finite,
                max_retries: 0,
                ..DeliveryPolicy::default()
            },
        }),
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));
    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(8);

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .with_signals(sig_tx)
        .router();

    let res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Read only the first chunk, then drop the response body before EOF.
    let mut body = res.into_body();
    let frame = body.frame().await.expect("first chunk").unwrap();
    assert_eq!(
        frame.into_data().unwrap(),
        Bytes::from_static(b"partial-chunk-")
    );
    drop(body);

    match sig_rx
        .try_recv()
        .expect("Failed signal emitted on pre-EOF drop when max_retries=0")
    {
        DataplaneSignal::Failed {
            transfer_process_id,
            code,
            reason,
        } => {
            assert_eq!(
                transfer_process_id,
                Urn::from_str("urn:transfer-process:proxy-sec-1").unwrap()
            );
            assert_eq!(code, "DATAPLANE_STREAM_ABORTED");
            assert_eq!(reason, "client disconnected before finite EOF");
        }
        other => panic!("expected Failed signal, got {other:?}"),
    }

    // Second request must be denied with 410 Gone without contacting upstream again.
    let second = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::GONE);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

/// Finite transfer with max_retries=1 permits one retry after pre-EOF drop and fails on the second drop.
#[tokio::test]
async fn finite_drop_before_eof_with_one_retry_allows_single_retry_then_fails() {
    let (upstream_url, hits) = spawn_slow_streaming_upstream().await;
    let dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: upstream_url,
            token_type: None,
            token: None,
        },
        Some(DataplaneRuntime {
            auth: ResolvedAuthCredentials::NoAuth,
            subscription: Value::Null,
            unsubscription: Value::Null,
            delivery_policy: DeliveryPolicy {
                lifetime: TransferLifetime::Finite,
                max_retries: 1,
                ..DeliveryPolicy::default()
            },
        }),
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));
    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(8);

    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .with_signals(sig_tx)
        .router();

    // 1st attempt: drop before EOF -> within max_retries=1, releases slot, no Failed signal.
    let first = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(first.status(), StatusCode::OK);
    let mut first_body = first.into_body();
    let _ = first_body.frame().await.expect("first chunk").unwrap();
    drop(first_body);
    assert!(
        sig_rx.try_recv().is_err(),
        "first drop within max_retries=1 must not emit Failed"
    );

    // 2nd attempt: allowed by retry budget, then dropped before EOF -> exhausts budget and emits Failed.
    let second = router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(second.status(), StatusCode::OK);
    let mut second_body = second.into_body();
    let _ = second_body.frame().await.expect("second chunk").unwrap();
    drop(second_body);

    match sig_rx
        .try_recv()
        .expect("Failed signal emitted on second pre-EOF drop")
    {
        DataplaneSignal::Failed { code, reason, .. } => {
            assert_eq!(code, "DATAPLANE_STREAM_ABORTED");
            assert_eq!(reason, "client disconnected before finite EOF");
        }
        other => panic!("expected Failed signal, got {other:?}"),
    }

    // 3rd attempt: finite slot remains locked -> 410 Gone.
    let third = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(third.status(), StatusCode::GONE);
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}

struct ScriptedDnsLookup {
    answers: Mutex<HashMap<String, Vec<SocketAddr>>>,
    calls: AtomicUsize,
}

impl ScriptedDnsLookup {
    fn new(entries: Vec<(&str, Vec<Ipv4Addr>)>) -> Self {
        let answers = entries
            .into_iter()
            .map(|(host, ips)| {
                (
                    host.to_string(),
                    ips.into_iter()
                        .map(|ip| SocketAddr::new(IpAddr::V4(ip), 0))
                        .collect(),
                )
            })
            .collect();
        Self {
            answers: Mutex::new(answers),
            calls: AtomicUsize::new(0),
        }
    }

    fn set_ips(&self, host: &str, ips: Vec<Ipv4Addr>) {
        self.answers.lock().unwrap().insert(
            host.to_string(),
            ips.into_iter()
                .map(|ip| SocketAddr::new(IpAddr::V4(ip), 0))
                .collect(),
        );
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait::async_trait]
impl HostDnsLookup for ScriptedDnsLookup {
    async fn lookup(&self, domain: &str) -> Result<Vec<SocketAddr>, std::io::Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.answers
            .lock()
            .unwrap()
            .get(domain)
            .cloned()
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "nxdomain"))
    }
}

/// Anti-SSRF DNS resolver blocks private/loopback/metadata IPs and pins validated IPs against DNS rebinding.
#[tokio::test]
async fn ssrf_dns_resolver_blocks_private_metadata_and_pins_validated_ips_against_rebinding() {
    let lookup = Arc::new(ScriptedDnsLookup::new(vec![
        (
            "metadata.attacker.test",
            vec![Ipv4Addr::new(169, 254, 169, 254)],
        ),
        ("loopback.attacker.test", vec![Ipv4Addr::new(127, 0, 0, 1)]),
        (
            "mixed.attacker.test",
            vec![
                Ipv4Addr::new(93, 184, 216, 34),
                Ipv4Addr::new(169, 254, 169, 254),
            ],
        ),
        ("rebind.example.test", vec![Ipv4Addr::new(93, 184, 216, 34)]),
    ]));
    let resolver = SsrfSafeDnsResolver::with_lookup(lookup.clone(), Duration::from_millis(80));

    // Private, loopback, metadata, and mixed global+metadata answers are rejected.
    for blocked in [
        "metadata.attacker.test",
        "loopback.attacker.test",
        "mixed.attacker.test",
    ] {
        assert_eq!(
            resolver.resolve_domain(blocked).await,
            Err(DnsSafetyError::ForbiddenPrivateIp),
            "{blocked} must be rejected by resolve_domain"
        );
        let reqwest_res = resolver.resolve(blocked.parse().unwrap()).await;
        assert!(
            reqwest_res.is_err(),
            "{blocked} must be rejected by reqwest::dns::Resolve"
        );
    }

    // Global IP is validated and cached on first lookup.
    let calls_before = lookup.call_count();
    let pinned = resolver
        .resolve_domain("rebind.example.test")
        .await
        .expect("global IP must pass validation");
    assert_eq!(
        pinned,
        vec![SocketAddr::new(
            IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)),
            0
        )]
    );
    assert_eq!(lookup.call_count(), calls_before + 1);

    // Simulate DNS rebinding immediately flipping the record to AWS metadata IP.
    lookup.set_ips(
        "rebind.example.test",
        vec![Ipv4Addr::new(169, 254, 169, 254)],
    );

    // reqwest socket resolution reuses the pinned validated IP without a second DNS query.
    let resolved_for_socket: Vec<SocketAddr> = resolver
        .resolve("rebind.example.test".parse().unwrap())
        .await
        .expect("pinned global IP must be served from L1 cache")
        .collect();
    assert_eq!(resolved_for_socket, pinned);
    assert_eq!(
        lookup.call_count(),
        calls_before + 1,
        "socket resolution must not perform a second DNS lookup within TTL"
    );

    // Once TTL expires, re-resolution observes the rebound metadata IP and blocks it.
    tokio::time::sleep(Duration::from_millis(100)).await;
    let after_ttl = resolver
        .resolve("rebind.example.test".parse().unwrap())
        .await;
    assert!(
        after_ttl.is_err(),
        "rebound metadata IP must be blocked once L1 TTL expires"
    );
    assert_eq!(lookup.call_count(), calls_before + 2);

    // A reqwest::Client wired with SsrfSafeDnsResolver rejects metadata hosts inside its connector.
    let client = reqwest::Client::builder()
        .dns_resolver(Arc::new(resolver))
        .build()
        .unwrap();
    let req_err = client
        .get("http://metadata.attacker.test/latest/meta-data/")
        .send()
        .await
        .expect_err("reqwest client must reject metadata host via SsrfSafeDnsResolver");
    assert!(
        req_err.is_connect(),
        "expected DNS/connect error, got: {req_err}"
    );
}

/// HttpDataProxy blocks domains resolving to metadata or loopback IPs via the pinned DNS resolver.
#[tokio::test]
async fn proxy_blocks_domain_resolving_to_metadata_or_loopback_ip() {
    let (local_upstream_url, captured) = spawn_upstream().await;
    let local_port = url::Url::parse(&local_upstream_url)
        .unwrap()
        .port()
        .unwrap();

    let lookup = Arc::new(ScriptedDnsLookup::new(vec![
        ("meta.evil.test", vec![Ipv4Addr::new(169, 254, 169, 254)]),
        ("local.evil.test", vec![Ipv4Addr::new(127, 0, 0, 1)]),
    ]));
    let resolver = Arc::new(SsrfSafeDnsResolver::with_lookup(
        lookup,
        Duration::from_secs(30),
    ));

    for target in [
        "http://meta.evil.test/latest/meta-data/".to_string(),
        format!("http://local.evil.test:{local_port}/upstream/secret"),
    ] {
        let dto = build_transfer_dto(
            TransferRole::Provider,
            InteractionMode::Pull,
            authed_ingress(),
            DataplaneProxyEgress::HttpProxy {
                path: target.clone(),
                token_type: None,
                token: None,
            },
            None,
        );
        let mut svc = MockDataplaneTransferServiceTrait::new();
        svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
        let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));
        let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(4);

        let router = HttpDataProxy::new(Arc::new(svc), repo)
            .with_dns_resolver(resolver.clone())
            .with_signals(sig_tx)
            .router();

        let res = router
            .oneshot(
                Request::builder()
                    .uri(format!("/{DP_ID}"))
                    .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::FORBIDDEN,
            "domain resolving to non-global IP must return 403: {target}"
        );
        assert!(matches!(
            sig_rx.try_recv().unwrap(),
            DataplaneSignal::Failed { ref code, .. } if code == "DATAPLANE_FORBIDDEN_TARGET"
        ));
    }
    assert!(
        captured.uri.lock().unwrap().is_empty(),
        "local upstream must never be contacted when domain resolves to loopback"
    );
}

/// Active Kafka push transfers (`DataplaneProxyIngress::NoOp`) and malformed ingress configs
/// fail closed with 403 Forbidden and never forward spoofed HTTP requests to the consumer sink.
#[tokio::test]
async fn rejects_noop_kafka_and_malformed_ingress_with_403_without_forwarding() {
    let (consumer_sink_url, captured) = spawn_upstream().await;
    let kafka_dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Push,
        DataplaneProxyIngress::NoOp,
        DataplaneProxyEgress::HttpProxy {
            path: format!("{consumer_sink_url}/sink"),
            token_type: Some("Bearer".to_string()),
            token: Some("consumer-sink-secret".to_string()),
        },
        None,
    );
    let mut corrupt_dto = kafka_dto.clone();
    corrupt_dto.inner.ingress_config = json!({"unexpected": true});

    for dto in [kafka_dto, corrupt_dto] {
        let mut svc = MockDataplaneTransferServiceTrait::new();
        svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
        let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));
        let router = HttpDataProxy::new(Arc::new(svc), repo)
            .with_allow_private_egress(true)
            .router();

        for req in [
            Request::builder()
                .method("POST")
                .uri(format!("/{DP_ID}"))
                .body(Body::from(r#"{"spoofed":true}"#))
                .unwrap(),
            Request::builder()
                .method("POST")
                .uri(format!("/{DP_ID}?ingress_token=anything"))
                .header("Authorization", "Bearer anything")
                .body(Body::from(r#"{"spoofed":true}"#))
                .unwrap(),
        ] {
            let res = router.clone().oneshot(req).await.unwrap();
            assert_eq!(res.status(), StatusCode::FORBIDDEN);
        }
    }
    assert!(
        captured.uri.lock().unwrap().is_empty(),
        "consumer sink must never receive HTTP proxy requests for a NoOp/corrupt ingress"
    );
}

/// Wildcard paths containing `..` are rejected with 403 without terminating the active transfer,
/// and valid wildcard paths are inserted before any query string on the base egress URL.
#[tokio::test]
async fn blocks_path_traversal_without_failing_transfer_and_merges_base_query_cleanly() {
    let (upstream_url, captured) = spawn_upstream().await;
    let dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: format!("{upstream_url}?tenant=acme"),
            token_type: None,
            token: None,
        },
        Some(DataplaneRuntime {
            auth: ResolvedAuthCredentials::ApiKey {
                key: "api_key".to_string(),
                value: "a+b=c&d".to_string(),
                location: connector_api::ApiKeyLocation::Query,
            },
            subscription: serde_json::Value::Null,
            unsubscription: serde_json::Value::Null,
            delivery_policy: DeliveryPolicy::default(),
        }),
    );

    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));
    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(4);
    let router = HttpDataProxy::new(Arc::new(svc), repo)
        .with_allow_private_egress(true)
        .with_signals(sig_tx)
        .router();

    for traversal in ["../admin", "items/%2e%2e/secret", "items/.."] {
        let res = router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/{DP_ID}/{traversal}"))
                    .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN, "{traversal}");
    }
    assert!(
        sig_rx.try_recv().is_err(),
        "caller path traversal attempt must not terminate the active transfer"
    );

    let ok_res = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}/sub?page=2"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_res.status(), StatusCode::OK);
    let forwarded_uri = captured.uri.lock().unwrap().clone();
    assert_eq!(
        forwarded_uri,
        "/upstream/sub?tenant=acme&page=2&api_key=a%2Bb%3Dc%26d"
    );
}

/// Multi-valued response headers (`Set-Cookie`) survive `copy_response_headers`, and OAuth2
/// refreshes reactively on an upstream `401` and retries the request once with the new token.
#[tokio::test]
async fn preserves_multivalue_headers_and_retries_once_on_upstream_oauth2_401() {
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use axum::Form;
    use connector_api::{
        AuthenticationConfig, ConnectorInstanceDto, ConnectorMetadata, HttpSpec, InteractionConfig,
        MockConnectorInstanceFacadeTrait, OAuthGrantType, ProtocolSpec, PullLifecycle,
        TemplateVecString, TokenExpireAction,
    };
    use dataplane::engine::dataplane_drivers::authentication::OAuthTokenRefresher;

    use crate::support::fixtures::plain_secret;

    let token_hits = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let idp_hits = token_hits.clone();
    let app = axum::Router::new()
        .route(
            "/oauth/token",
            post(
                move |Form(_): Form<std::collections::HashMap<String, String>>| {
                    let hits = idp_hits.clone();
                    async move {
                        let n = hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                        axum::Json(json!({
                            "access_token": format!("fresh-token-{n}"),
                            "token_type": "Bearer",
                            "expires_in": 300
                        }))
                    }
                },
            ),
        )
        .route(
            "/protected",
            get(|headers: axum::http::HeaderMap| async move {
                let auth = headers
                    .get(axum::http::header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or_default();
                if auth == "Bearer fresh-token-1" {
                    let mut resp_headers = axum::http::HeaderMap::new();
                    resp_headers.append(
                        axum::http::header::SET_COOKIE,
                        "a=1; Path=/".parse().unwrap(),
                    );
                    resp_headers.append(
                        axum::http::header::SET_COOKIE,
                        "b=2; Path=/".parse().unwrap(),
                    );
                    (StatusCode::OK, resp_headers, "ok").into_response()
                } else {
                    (StatusCode::UNAUTHORIZED, "revoked").into_response()
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    let conn_urn = Urn::from_str("urn:connector-instance:proxy-oauth-401").unwrap();
    let now = u64::try_from(chrono::Utc::now().timestamp()).unwrap();
    let mut dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: format!("http://{addr}/protected"),
            token_type: None,
            token: None,
        },
        Some(DataplaneRuntime {
            auth: ResolvedAuthCredentials::OAuth2 {
                access_token: "revoked-early-token".to_string(),
                token_type: "Bearer".to_string(),
                expires_at: Some(now + 600),
                refresh_token: Some("rt-1".to_string()),
            },
            subscription: serde_json::Value::Null,
            unsubscription: serde_json::Value::Null,
            delivery_policy: DeliveryPolicy::default(),
        }),
    );
    dto.inner.connector_instance_id = Some(conn_urn.to_string());

    let shared_dto = Arc::new(Mutex::new(dto));
    let mut svc = MockDataplaneTransferServiceTrait::new();
    let get_dto = shared_dto.clone();
    svc.expect_get_one()
        .returning(move |_, _| Ok(get_dto.lock().unwrap().clone()));
    let edit_dto = shared_dto.clone();
    svc.expect_edit().returning(move |_, _, cmd| {
        let mut g = edit_dto.lock().unwrap();
        if let Some(fc) = &cmd.flow_control {
            g.inner.flow_control = Some(fc.clone());
        }
        Ok(g.clone())
    });
    let svc = Arc::new(svc);

    let connector = ConnectorInstanceDto {
        id: conn_urn,
        user_id: "tenant-1".to_string(),
        metadata: ConnectorMetadata {
            name: Some("oauth-401".into()),
            author: None,
            description: None,
            version: Some("1.0".into()),
            created_at: None,
        },
        authentication_config: AuthenticationConfig::OAuth2 {
            grant_type: OAuthGrantType::ClientCredentials,
            token_url: format!("http://{addr}/oauth/token"),
            client_id: "c1".to_string(),
            client_secret: plain_secret("s1"),
            scopes: TemplateVecString::Value(vec![]),
            on_token_expire: TokenExpireAction::RefreshOrRefetch,
        },
        interaction: InteractionConfig::Pull(PullLifecycle {
            lifetime: Default::default(),
            max_retries: None,
            policy_cache_ttl_secs: None,
            data_access: ProtocolSpec::Http(HttpSpec {
                url_template: format!("http://{addr}/protected"),
                method: TemplateVecString::Value(vec!["GET".into()]),
                headers: None,
                body_template: None,
            }),
        }),
        distribution_id: Urn::from_str("urn:distribution:1").unwrap(),
    };
    let mut conn_facade = MockConnectorInstanceFacadeTrait::new();
    conn_facade
        .expect_get_instance_by_id()
        .returning(move |_| Ok(Some(connector.clone())));

    let refresher = Arc::new(
        OAuthTokenRefresher::new(svc.clone(), Arc::new(conn_facade))
            .with_allow_private_egress(true),
    );
    let repo = mock_repo_recording_events(Arc::new(Mutex::new(Vec::new())));
    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(4);
    let router = HttpDataProxy::new(svc, repo)
        .with_allow_private_egress(true)
        .with_oauth_refresher(refresher)
        .with_signals(sig_tx)
        .router();

    let res = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(
        sig_rx.try_recv().is_err(),
        "recovered 401 refresh must not emit Failed signal"
    );
    assert_eq!(token_hits.load(std::sync::atomic::Ordering::SeqCst), 1);

    let cookies: Vec<&str> = res
        .headers()
        .get_all(axum::http::header::SET_COOKIE)
        .iter()
        .map(|v| v.to_str().unwrap())
        .collect();
    assert_eq!(cookies, vec!["a=1; Path=/", "b=2; Path=/"]);
}

/// End-to-end two-hop Consumer -> Provider -> Private Backend test verifying semantic error
/// propagation (`POLICY_QUOTA_EXHAUSTED`, `PROVIDER_ORIGIN_REJECTED`, `PROVIDER_ORIGIN_AUTH_ERROR`),
/// private origin body masking, no false consumer auth failure on origin 401, and Consumer `TransferEvent` enrichment.
#[tokio::test]
async fn propagates_typed_policy_and_origin_errors_to_consumer_while_masking_private_bodies() {
    use dataplane::proxy::http::DATAPLANE_ERROR_HEADER;

    // 1. Private backend origin returning scripted responses with sensitive internal details.
    let step = Arc::new(AtomicUsize::new(0));
    let step_handler = step.clone();
    let origin_app = Router::new().route(
        "/orders",
        any(move || {
            let s = step_handler.fetch_add(1, Ordering::SeqCst);
            async move {
                match s {
                    0 => (StatusCode::OK, "order-payload-1"),
                    1 => (
                        StatusCode::NOT_FOUND,
                        "SQL error on table internal_secret_orders: row missing",
                    ),
                    _ => (
                        StatusCode::UNAUTHORIZED,
                        "internal vault api_key=super-secret-xyz expired",
                    ),
                }
            }
        }),
    );
    let origin_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin_addr = origin_listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(origin_listener, origin_app).await;
    });

    // 2. Provider Dataplane Proxy #1: quota-bounded (`odrl:count lteq 1`) to test 410 propagation.
    const PROV_QUOTA_DP: &str = "urn:dataplane-transfer:prov-quota-1";
    const PROV_TOKEN: &str = "provider-peer-cap-token";
    let (quota_gate, _store, _) = gate_with_window(
        vec![OdrlConstraint::atomic("odrl:count", "odrl:lteq", 1_u64)],
        None,
        None,
    );
    let mut prov_quota_dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        DataplaneProxyIngress::HttpListener {
            path: format!("/dataplane/proxy/{PROV_QUOTA_DP}"),
            token_type: Some("Bearer".to_string()),
            token: Some(PROV_TOKEN.to_string()),
        },
        DataplaneProxyEgress::HttpProxy {
            path: format!("http://{origin_addr}/orders"),
            token_type: None,
            token: None,
        },
        None,
    );
    prov_quota_dto.inner.id = PROV_QUOTA_DP.to_string();
    prov_quota_dto.inner.transfer_process_id = "urn:transfer-process:gate-1".to_string();

    // Provider Dataplane Proxy #2: ungated to exercise private origin 404 and 401 -> 502 masking.
    const PROV_ORIGIN_DP: &str = "urn:dataplane-transfer:prov-origin-2";
    let mut prov_origin_dto = prov_quota_dto.clone();
    prov_origin_dto.inner.id = PROV_ORIGIN_DP.to_string();
    prov_origin_dto.inner.transfer_process_id = "urn:transfer-process:origin-2".to_string();

    let mut prov_quota_svc = MockDataplaneTransferServiceTrait::new();
    prov_quota_svc
        .expect_get_one()
        .returning(move |_, _| Ok(prov_quota_dto.clone()));
    let prov_quota_router = HttpDataProxy::new(
        Arc::new(prov_quota_svc),
        mock_repo_recording_events(Arc::new(Mutex::new(Vec::new()))),
    )
    .with_allow_private_egress(true)
    .with_gate(Some(Arc::new(quota_gate)))
    .router();
    let prov_quota_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let prov_quota_addr = prov_quota_listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(prov_quota_listener, prov_quota_router).await;
    });

    let mut prov_origin_svc = MockDataplaneTransferServiceTrait::new();
    prov_origin_svc
        .expect_get_one()
        .returning(move |_, _| Ok(prov_origin_dto.clone()));
    let (prov_sig_tx, mut prov_sig_rx) = DataplaneSignalSender::open(8);
    let prov_origin_router = HttpDataProxy::new(
        Arc::new(prov_origin_svc),
        mock_repo_recording_events(Arc::new(Mutex::new(Vec::new()))),
    )
    .with_allow_private_egress(true)
    .with_signals(prov_sig_tx)
    .router();
    let prov_origin_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let prov_origin_addr = prov_origin_listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(prov_origin_listener, prov_origin_router).await;
    });

    // 3. Consumer Dataplane Proxy routing to the two provider endpoints.
    const CONS_QUOTA_DP: &str = "urn:dataplane-transfer:cons-quota-1";
    const CONS_ORIGIN_DP: &str = "urn:dataplane-transfer:cons-origin-2";
    let mut cons_quota_dto = build_transfer_dto(
        TransferRole::Consumer,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: format!("http://{prov_quota_addr}/{PROV_QUOTA_DP}"),
            token_type: Some("Bearer".to_string()),
            token: Some(PROV_TOKEN.to_string()),
        },
        None,
    );
    cons_quota_dto.inner.id = CONS_QUOTA_DP.to_string();

    let mut cons_origin_dto = build_transfer_dto(
        TransferRole::Consumer,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: format!("http://{prov_origin_addr}/{PROV_ORIGIN_DP}"),
            token_type: Some("Bearer".to_string()),
            token: Some(PROV_TOKEN.to_string()),
        },
        None,
    );
    cons_origin_dto.inner.id = CONS_ORIGIN_DP.to_string();

    let mut cons_svc = MockDataplaneTransferServiceTrait::new();
    cons_svc.expect_get_one().returning(move |_, id| {
        if id.as_str() == CONS_QUOTA_DP {
            Ok(cons_quota_dto.clone())
        } else {
            Ok(cons_origin_dto.clone())
        }
    });
    let cons_events = Arc::new(Mutex::new(Vec::new()));
    let (cons_sig_tx, mut cons_sig_rx) = DataplaneSignalSender::open(8);
    let cons_router = HttpDataProxy::new(
        Arc::new(cons_svc),
        mock_repo_recording_events(cons_events.clone()),
    )
    .with_allow_private_egress(true)
    .with_signals(cons_sig_tx)
    .router();

    // Hop A1: First pull within `count lteq 1` -> 200 OK.
    let ok_res = cons_router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{CONS_QUOTA_DP}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_res.status(), StatusCode::OK);

    // Hop A2: Second pull exceeds quota -> Consumer receives 410 POLICY_QUOTA_EXHAUSTED (not "upstream error"!).
    let quota_res = cons_router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{CONS_QUOTA_DP}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(quota_res.status(), StatusCode::GONE);
    assert_eq!(
        quota_res.headers().get(DATAPLANE_ERROR_HEADER).unwrap(),
        "POLICY_QUOTA_EXHAUSTED"
    );
    let quota_json: Value =
        serde_json::from_slice(&quota_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(quota_json["error"], "POLICY_QUOTA_EXHAUSTED");
    assert_eq!(quota_json["category"], "policy");
    assert_eq!(quota_json["origin"], "provider_dataplane");
    assert_eq!(quota_json["via"], "consumer_dataplane");
    assert_eq!(quota_json["retryable"], false);

    // Hop B1: Provider private origin returns 404 with SQL leak -> Consumer gets sanitized 404 envelope.
    let not_found_res = cons_router
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/{CONS_ORIGIN_DP}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(not_found_res.status(), StatusCode::NOT_FOUND);
    let nf_text = String::from_utf8(
        not_found_res
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(
        !nf_text.contains("internal_secret_orders"),
        "private origin body leaked across dataspace: {nf_text}"
    );
    let nf_json: Value = serde_json::from_str(&nf_text).unwrap();
    assert_eq!(nf_json["error"], "PROVIDER_ORIGIN_REJECTED");
    assert_eq!(nf_json["category"], "origin");
    assert_eq!(nf_json["via"], "consumer_dataplane");

    // Hop B2: Provider private origin returns 401 -> translated to 502 PROVIDER_ORIGIN_AUTH_ERROR,
    // failing the provider dataplane WITHOUT tricking the consumer into DATAPLANE_PEER_AUTH_REJECTED.
    let auth_err_res = cons_router
        .oneshot(
            Request::builder()
                .uri(format!("/{CONS_ORIGIN_DP}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(auth_err_res.status(), StatusCode::BAD_GATEWAY);
    let auth_text = String::from_utf8(
        auth_err_res
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(
        !auth_text.contains("super-secret-xyz"),
        "private origin secret leaked across dataspace: {auth_text}"
    );
    let auth_json: Value = serde_json::from_str(&auth_text).unwrap();
    assert_eq!(auth_json["error"], "PROVIDER_ORIGIN_AUTH_ERROR");
    assert_eq!(auth_json["retryable"], false);

    match prov_sig_rx
        .try_recv()
        .expect("provider emits DATAPLANE_UPSTREAM_AUTH_REJECTED")
    {
        DataplaneSignal::Failed { code, .. } => {
            assert_eq!(code, "DATAPLANE_UPSTREAM_AUTH_REJECTED");
        }
        other => panic!("unexpected provider signal: {other:?}"),
    }
    assert!(
        cons_sig_rx.try_recv().is_err(),
        "consumer must not mistake provider-origin 401 for DATAPLANE_PEER_AUTH_REJECTED"
    );

    // Consumer TransferEvents carry Warn/Error severity and structured semantic codes for the GUI.
    let recorded = cons_events.lock().unwrap();
    assert_eq!(recorded.len(), 4);
    assert_eq!(recorded[0].level, transfer_event::LogLevel::Info);
    assert_eq!(recorded[1].level, transfer_event::LogLevel::Warn);
    assert_eq!(
        recorded[1].data.as_ref().unwrap()["code"],
        "POLICY_QUOTA_EXHAUSTED"
    );
    assert_eq!(recorded[2].level, transfer_event::LogLevel::Warn);
    assert_eq!(
        recorded[2].data.as_ref().unwrap()["code"],
        "PROVIDER_ORIGIN_REJECTED"
    );
    assert_eq!(recorded[3].level, transfer_event::LogLevel::Error);
    assert_eq!(
        recorded[3].data.as_ref().unwrap()["code"],
        "PROVIDER_ORIGIN_AUTH_ERROR"
    );
}

/// What a provider answers and records when it refuses a pull of `path` under `gate`: the answer's
/// envelope and the event's data.
async fn refused_by_provider(gate: DataAccessGate, path: &str) -> (Value, Value) {
    let mut dto = build_transfer_dto(
        TransferRole::Provider,
        InteractionMode::Pull,
        authed_ingress(),
        DataplaneProxyEgress::HttpProxy {
            path: "http://origin.test/orders".to_string(),
            token_type: None,
            token: None,
        },
        None,
    );
    dto.inner.transfer_process_id = "urn:transfer-process:gate-1".to_string();
    let mut svc = MockDataplaneTransferServiceTrait::new();
    svc.expect_get_one().returning(move |_, _| Ok(dto.clone()));
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let router = HttpDataProxy::new(Arc::new(svc), mock_repo_recording_events(recorded.clone()))
        .with_gate(Some(Arc::new(gate)))
        .router();

    let res = router
        .oneshot(
            Request::builder()
                .uri(format!("/{DP_ID}{path}"))
                .header("Authorization", format!("Bearer {TEST_CAP_TOKEN}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    let body = res.into_body().collect().await.unwrap().to_bytes();
    let events = recorded.lock().unwrap();
    assert_eq!(events.len(), 1, "one refusal, one event");
    assert_eq!(events[0].level, transfer_event::LogLevel::Warn);
    (
        serde_json::from_slice(&body).unwrap(),
        events[0].data.clone().unwrap(),
    )
}

/// The provider's event of a refusal says the same as its answer: code, category, origin, status
/// and whether to retry.
#[tokio::test]
async fn provider_refusals_are_recorded_as_they_are_answered() {
    let count = |uses: u64| vec![OdrlConstraint::atomic("odrl:count", "odrl:lteq", uses)];
    let expired = Some(chrono::Utc::now() - chrono::TimeDelta::minutes(1));
    let mut unloadable = MockTransferPolicyPortTrait::new();
    unloadable
        .expect_resolve_group()
        .returning(|_| Err(Errors::crazy("agreement is not finalized")));
    let unloadable = DataAccessGate::new(
        Arc::new(unloadable),
        frozen().pdp.clone(),
        CredentialSource::default(),
    );
    let stranger = vec![OdrlConstraint::atomic(
        "eunomia:participant",
        "odrl:eq",
        "did:x",
    )];

    let cases = [
        (gate_over(stranger).0, "", "POLICY_DENIED", "policy", false),
        (
            gate_with_window(count(5), None, expired).0,
            "",
            "AGREEMENT_INACTIVE",
            "policy",
            false,
        ),
        (unloadable, "", "POLICY_UNAVAILABLE", "policy", true),
        (
            gate_over(count(0)).0,
            "",
            "POLICY_QUOTA_EXHAUSTED",
            "policy",
            false,
        ),
        (
            gate_over(vec![]).0,
            "/../admin",
            "INVALID_REQUEST_PATH",
            "request",
            false,
        ),
    ];
    for (gate, path, code, category, retryable) in cases {
        let (answer, event) = refused_by_provider(gate, path).await;
        assert_eq!(answer["error"], code);
        assert_eq!(event["code"], code);
        assert_eq!(event["category"], category, "{code}");
        assert_eq!(event["retryable"], retryable, "{code}");
        for field in ["category", "origin", "status", "retryable"] {
            assert_eq!(event[field], answer[field], "{code}: {field}");
        }
    }
}
