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

//! Unit and integration tests for the Kafka `PUSH` relay engine (`KafkaLeaseManager`,
//! `KafkaRelaySupervisor`, `KafkaRelayWorker`, `KafkaRecovery`, `KafkaProviderPushConfigurator`,
//! `KafkaPubSubscriber`, and `DataplaneDriverFactory`).

use std::collections::VecDeque;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::support::settings::transfer_config_fixture;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::Router;
use common_test_utils::scopes::TestUsers;
use connector_api::{
    AuthenticationConfig, ConnectorInstanceDto, ConnectorMetadata, InteractionConfig,
    KafkaOffsetReset, KafkaSaslMechanism, KafkaSecurityProtocol, KafkaSpec,
    MockConnectorInstanceFacadeTrait, ProtocolSpec, PullLifecycle, PushLifecycle,
    TemplateVecString, TransferLifetime,
};
use dataplane::data::factory_trait::MockDataplaneRepoTrait;
use dataplane::data::repo::dataplane_transfer::MockDataplaneTransfersRepo;
use dataplane::data::sea_orm::orm::dataplane_transfers;
use dataplane::engine::dataplane_manager::dataplane_commands::{
    DataplaneInitCommandDirection, DataplaneInitCommandTypes,
};
use dataplane::engine::dataplane_manager::dataplane_context::DataplaneContext;
use dataplane::engine::dataplane_manager::dataplane_driver_factory::{
    DataplaneDriverFactory, DataplaneDriverFactoryTrait,
};
use dataplane::engine::dataplane_manager::dataplane_proxy::{
    DataplaneProxyEgress, DataplaneProxyIngress,
};
use dataplane::engine::dataplane_manager::dataplane_runtime::{DataplaneRuntime, DeliveryPolicy};
use dataplane::entities::dataplane_transfers::{
    DataplaneRole, DataplaneTransferDto, InteractionMode, TransferState,
};
use dataplane::proxy::DeliveryTracker;
use dataplane::relay::rdkafka_value::RdkafkaValue;
use dataplane::relay::{
    KafkaConsumerConfig, KafkaConsumerFactory, KafkaConsumerSession, KafkaLeaseManager,
    KafkaRecord, KafkaRelaySupervisor, LeaseBackendTrait, LeaseRenewOutcome,
    RdkafkaConsumerFactory, DEFAULT_KAFKA_LEASE_TTL_MS,
};
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use dataplane::workers::{KafkaRecovery, ProxyAuditWorker};
use dataplane::{DataplaneAddress, DataplaneSignalSender};
use dataplane_spi::entities::DataplaneSignal;
use policy_spi::odrl::OdrlConstraint;
use tokio::net::TcpListener;
use tokio::sync::Notify;
use urn::Urn;
use ymir_core::errors::Outcome;

use crate::support::gates::gate_over;

const DP_URN: &str = "urn:dataplane-transfer:kafka-1";
const TP_URN: &str = "urn:transfer-process:kafka-1";
const CONNECTOR_URN: &str = "urn:connector-instance:kafka-1";

#[derive(Clone, Debug)]
struct CapturedDelivery {
    headers: HeaderMap,
    body: Vec<u8>,
}

#[derive(Clone)]
struct SinkState {
    deliveries: Arc<Mutex<Vec<CapturedDelivery>>>,
    status: StatusCode,
    notify: Arc<Notify>,
}

async fn spawn_http_sink(status: StatusCode) -> (String, SinkState) {
    let state = SinkState {
        deliveries: Arc::new(Mutex::new(Vec::new())),
        status,
        notify: Arc::new(Notify::new()),
    };
    let state_for_route = state.clone();
    let app = Router::new()
        .route(
            "/sink",
            post(
                |State(st): State<SinkState>, headers: HeaderMap, body: Bytes| async move {
                    st.deliveries.lock().unwrap().push(CapturedDelivery {
                        headers,
                        body: body.to_vec(),
                    });
                    st.notify.notify_waiters();
                    st.status
                },
            ),
        )
        .with_state(state_for_route);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}/sink"), state)
}

type CommittedEntry = (String, i32, i64, bool);

/// Deterministic in-memory Kafka consumer factory for fast unit tests.
#[derive(Clone)]
struct MockKafkaBroker {
    queue: Arc<Mutex<VecDeque<KafkaRecord>>>,
    committed: Arc<Mutex<Vec<CommittedEntry>>>,
    item_ready: Arc<Notify>,
}

impl MockKafkaBroker {
    fn new(initial: Vec<KafkaRecord>) -> Self {
        Self {
            queue: Arc::new(Mutex::new(initial.into())),
            committed: Arc::new(Mutex::new(Vec::new())),
            item_ready: Arc::new(Notify::new()),
        }
    }

    fn publish(&self, record: KafkaRecord) {
        self.queue.lock().unwrap().push_back(record);
        self.item_ready.notify_waiters();
    }

    fn committed_offsets(&self) -> Vec<(String, i32, i64)> {
        self.committed
            .lock()
            .unwrap()
            .iter()
            .map(|(t, p, o, _)| (t.clone(), *p, *o))
            .collect()
    }

    fn committed_with_mode(&self) -> Vec<(String, i32, i64, bool)> {
        self.committed.lock().unwrap().clone()
    }
}

struct MockKafkaSession {
    broker: MockKafkaBroker,
}

#[async_trait::async_trait]
impl KafkaConsumerSession for MockKafkaSession {
    async fn recv(&mut self) -> Result<KafkaRecord, String> {
        loop {
            let notified = self.broker.item_ready.notified();
            if let Some(rec) = self.broker.queue.lock().unwrap().pop_front() {
                return Ok(rec);
            }
            notified.await;
        }
    }

    async fn commit(
        &mut self,
        topic: &str,
        partition: i32,
        offset: i64,
        sync: bool,
    ) -> Result<(), String> {
        self.broker
            .committed
            .lock()
            .unwrap()
            .push((topic.to_string(), partition, offset, sync));
        Ok(())
    }
}

#[async_trait::async_trait]
impl KafkaConsumerFactory for MockKafkaBroker {
    async fn preflight(&self, _cfg: &KafkaConsumerConfig) -> Outcome<()> {
        Ok(())
    }

    async fn create_session(
        &self,
        _cfg: &KafkaConsumerConfig,
    ) -> Outcome<Box<dyn KafkaConsumerSession>> {
        Ok(Box::new(MockKafkaSession {
            broker: self.clone(),
        }))
    }
}

fn kafka_connector_fixture(
    lifetime: TransferLifetime,
    max_retries: Option<u32>,
) -> ConnectorInstanceDto {
    ConnectorInstanceDto {
        id: Urn::from_str(CONNECTOR_URN).unwrap(),
        user_id: "tenant-1".to_string(),
        metadata: ConnectorMetadata {
            name: Some("kafka-telemetry".into()),
            author: Some("UPM".into()),
            description: None,
            version: Some("1.0.0".into()),
            created_at: None,
        },
        authentication_config: AuthenticationConfig::NoAuth,
        interaction: InteractionConfig::Push(PushLifecycle {
            lifetime,
            max_retries,
            policy_cache_ttl_secs: None,
            subscribe: ProtocolSpec::Kafka(KafkaSpec {
                brokers: TemplateVecString::Value(vec!["127.0.0.1:9092".to_string()]),
                topic: "telemetry.v1".to_string(),
                group_id: Some("ds-test-group".to_string()),
                auto_offset_reset: KafkaOffsetReset::Earliest,
                ..Default::default()
            }),
            unsubscribe: None,
        }),
        distribution_id: Urn::from_str("urn:distribution:kafka-1").unwrap(),
    }
}

fn dataplane_model_fixture(sink_url: &str, policy: DeliveryPolicy) -> dataplane_transfers::Model {
    let egress = DataplaneProxyEgress::HttpProxy {
        path: sink_url.to_string(),
        token_type: Some("Bearer".to_string()),
        token: Some("sink-cap-token".to_string()),
    };
    let runtime = DataplaneRuntime {
        delivery_policy: policy,
        ..Default::default()
    };
    dataplane_transfers::Model {
        user_id: "tenant-1".to_string(),
        user_role: ymir_core::types::access::RolePath::root(),
        visibility: ymir_core::types::access::Visibility::Private,
        id: DP_URN.to_string(),
        transfer_process_id: TP_URN.to_string(),
        role: DataplaneRole::Provider,
        interaction_mode: InteractionMode::Push,
        state: TransferState::Started,
        connector_instance_id: Some(CONNECTOR_URN.to_string()),
        ingress_config: serde_json::to_value(DataplaneProxyIngress::NoOp).unwrap(),
        egress_config: serde_json::to_value(egress).unwrap(),
        flow_control: Some(serde_json::to_value(runtime).unwrap()),
        created_at: chrono::Utc::now().into(),
        updated_at: None,
    }
}

async fn build_provider_context(
    connector: ConnectorInstanceDto,
    sink_url: &str,
    policy: DeliveryPolicy,
) -> DataplaneContext {
    let model = dataplane_model_fixture(sink_url, policy);
    let mut mock_svc = MockDataplaneTransferServiceTrait::new();
    mock_svc.expect_create().returning(move |_, _| {
        Ok(DataplaneTransferDto {
            inner: model.clone(),
            fields: Default::default(),
            logs: vec![],
        })
    });

    let mut ctx = DataplaneContext::from_init(
        Arc::new(mock_svc),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
        DataplaneInitCommandTypes::AsProvider {
            owner: TestUsers::owner("tenant-1"),
            transfer_process_id: Urn::from_str(TP_URN).unwrap(),
            connector_instance: connector,
            direction: DataplaneInitCommandDirection::Push {
                data_address: Some(DataplaneAddress {
                    endpoint_type: "HTTP".to_string(),
                    endpoint: sink_url.to_string(),
                    authorization_type: Some("Bearer".to_string()),
                    authorization: Some("sink-cap-token".to_string()),
                }),
            },
        },
    )
    .await
    .unwrap();
    ctx.set_runtime(DataplaneRuntime {
        delivery_policy: policy,
        ..Default::default()
    });
    ctx
}

#[tokio::test]
async fn driver_factory_resolves_kafka_provider_push_and_rejects_kafka_pull() {
    let push_connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    let ctx = build_provider_context(
        push_connector,
        "http://127.0.0.1:9999/sink",
        DeliveryPolicy::default(),
    )
    .await;

    let factory = DataplaneDriverFactory::new();
    let driver = factory
        .get_or_create_driver(&ctx)
        .expect("Kafka Provider Push driver must resolve");
    assert!(driver.subscriber.is_some());

    let configured_ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .expect("proxy configuration succeeds");
    let proxy = configured_ctx.proxy().expect("proxy set");
    assert!(matches!(proxy.ingress(), DataplaneProxyIngress::NoOp));
    assert!(matches!(
        proxy.egress(),
        DataplaneProxyEgress::HttpProxy { path, token, .. }
        if path == "http://127.0.0.1:9999/sink" && token.as_deref() == Some("sink-cap-token")
    ));

    // Kafka in PULL mode must be rejected by the driver factory as well.
    let mut pull_connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    pull_connector.interaction = InteractionConfig::Pull(PullLifecycle {
        lifetime: TransferLifetime::Infinite,
        max_retries: None,
        policy_cache_ttl_secs: None,
        data_access: ProtocolSpec::Kafka(KafkaSpec {
            brokers: TemplateVecString::Value(vec!["127.0.0.1:9092".to_string()]),
            topic: "telemetry.v1".to_string(),
            ..Default::default()
        }),
    });
    let mut mock_svc = MockDataplaneTransferServiceTrait::new();
    mock_svc.expect_create().returning(|_, _| {
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
                id: DP_URN.to_string(),
                transfer_process_id: TP_URN.to_string(),
                role: DataplaneRole::Provider,
                interaction_mode: InteractionMode::Pull,
                state: TransferState::Configuring,
                connector_instance_id: Some(CONNECTOR_URN.to_string()),
                ingress_config: serde_json::json!("NoOp"),
                egress_config: serde_json::json!("NoOp"),
                flow_control: None,
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });
    let pull_ctx = DataplaneContext::from_init(
        Arc::new(mock_svc),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
        DataplaneInitCommandTypes::AsProvider {
            owner: TestUsers::owner("tenant-1"),
            transfer_process_id: Urn::from_str(TP_URN).unwrap(),
            connector_instance: pull_connector,
            direction: DataplaneInitCommandDirection::Pull { data_address: None },
        },
    )
    .await
    .unwrap();
    assert!(factory.get_or_create_driver(&pull_ctx).is_err());
}

#[tokio::test]
async fn kafka_lease_manager_exclusivity_renewal_and_expiry_failover() {
    let lease_a = KafkaLeaseManager::in_memory()
        .with_replica_id("replica-a")
        .with_ttl_ms(80);

    assert!(lease_a.acquire(DP_URN).await);
    // Idempotent re-acquire by the same replica succeeds.
    assert!(lease_a.acquire(DP_URN).await);
    assert!(lease_a.renew(DP_URN).await);

    // Explicit release makes the lease immediately available.
    lease_a.release(DP_URN).await;
    assert!(!lease_a.renew(DP_URN).await);
    assert!(lease_a.acquire(DP_URN).await);

    // Expiry allows renewal to fail once TTL elapses without heartbeats.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!lease_a.renew(DP_URN).await);
}

#[tokio::test]
async fn kafka_relay_streams_records_with_headers_and_commits_offsets_through_suspend_resume() {
    let (sink_url, sink) = spawn_http_sink(StatusCode::OK).await;
    let record_1 = KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 2,
        offset: 41,
        timestamp_ms: Some(1_762_000_123_000),
        key: Some(b"sensor-7".to_vec()),
        payload: br#"{"temp":22.4}"#.to_vec(),
    };
    let broker = MockKafkaBroker::new(vec![record_1]);

    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(
            Arc::new(KafkaLeaseManager::in_memory()),
            Arc::new(broker.clone()),
        )
        .with_allow_private_egress(true)
        .with_backoff_ms(vec![10]),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor.clone());

    let connector = kafka_connector_fixture(TransferLifetime::Infinite, Some(2));
    let ctx = build_provider_context(connector, &sink_url, DeliveryPolicy::default()).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    let subscriber = driver.subscriber.as_ref().unwrap();

    // Start (subscribe) -> record_1 relayed to HTTP sink.
    let started_ctx = subscriber
        .subscribe(&ctx)
        .await
        .expect("subscribe succeeds");
    assert_eq!(
        started_ctx.runtime().unwrap().subscription["protocol"],
        "KAFKA"
    );

    tokio::time::timeout(Duration::from_secs(2), async {
        while sink.deliveries.lock().unwrap().is_empty() {
            sink.notify.notified().await;
        }
    })
    .await
    .expect("first record delivered");

    {
        let deliveries = sink.deliveries.lock().unwrap();
        assert_eq!(deliveries.len(), 1);
        let d = &deliveries[0];
        assert_eq!(d.body, br#"{"temp":22.4}"#);
        assert_eq!(
            d.headers.get("authorization").unwrap(),
            "Bearer sink-cap-token"
        );
        assert_eq!(d.headers.get("content-type").unwrap(), "application/json");
        assert_eq!(d.headers.get("x-kafka-topic").unwrap(), "telemetry.v1");
        assert_eq!(d.headers.get("x-kafka-partition").unwrap(), "2");
        assert_eq!(d.headers.get("x-kafka-offset").unwrap(), "41");
        assert_eq!(d.headers.get("x-kafka-timestamp").unwrap(), "1762000123000");
        assert_eq!(d.headers.get("x-kafka-key").unwrap(), "sensor-7");
    }

    // Wait briefly for commit after 2xx.
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(
        broker.committed_offsets(),
        vec![("telemetry.v1".to_string(), 2, 41)]
    );

    // Suspend (unsubscribe) -> worker stops cleanly.
    let stopped_ctx = subscriber
        .unsubscribe(&started_ctx)
        .await
        .expect("unsubscribe succeeds");
    assert_eq!(
        stopped_ctx.runtime().unwrap().unsubscription["stopped"],
        true
    );
    assert!(!supervisor.is_running(DP_URN));

    // Publish while suspended -> not delivered until resumed!
    broker.publish(KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 2,
        offset: 42,
        timestamp_ms: None,
        key: Some(vec![0xff, 0x00]),
        payload: b"raw-bytes".to_vec(),
    });
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(sink.deliveries.lock().unwrap().len(), 1);

    // Resume (subscribe) -> delivers offset 42 with binary base64 key + octet-stream!
    let resumed_ctx = subscriber
        .subscribe(&stopped_ctx)
        .await
        .expect("resume subscribe succeeds");
    tokio::time::timeout(Duration::from_secs(2), async {
        while sink.deliveries.lock().unwrap().len() < 2 {
            sink.notify.notified().await;
        }
    })
    .await
    .expect("second record delivered on resume");

    {
        let deliveries = sink.deliveries.lock().unwrap();
        let d2 = &deliveries[1];
        assert_eq!(d2.body, b"raw-bytes");
        assert_eq!(
            d2.headers.get("content-type").unwrap(),
            "application/octet-stream"
        );
        assert_eq!(d2.headers.get("x-kafka-key").unwrap(), "base64:/wA=");
    }

    // Terminate (unsubscribe).
    let _ = subscriber.unsubscribe(&resumed_ctx).await.unwrap();
    assert!(!supervisor.is_running(DP_URN));
}

#[tokio::test]
async fn kafka_relay_finite_lifetime_completes_after_single_record() {
    let (sink_url, sink) = spawn_http_sink(StatusCode::ACCEPTED).await;
    let broker = MockKafkaBroker::new(vec![
        KafkaRecord {
            topic: "telemetry.v1".to_string(),
            partition: 0,
            offset: 0,
            timestamp_ms: None,
            key: None,
            payload: br#"{"seq":1}"#.to_vec(),
        },
        KafkaRecord {
            topic: "telemetry.v1".to_string(),
            partition: 0,
            offset: 1,
            timestamp_ms: None,
            key: None,
            payload: br#"{"seq":2}"#.to_vec(),
        },
    ]);

    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(8);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(
            Arc::new(KafkaLeaseManager::in_memory()),
            Arc::new(broker.clone()),
        )
        .with_signals(sig_tx)
        .with_tracker(Arc::new(DeliveryTracker::in_memory()))
        .with_allow_private_egress(true),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor);

    let policy = DeliveryPolicy {
        lifetime: TransferLifetime::Finite,
        max_retries: 2,
        ..DeliveryPolicy::default()
    };
    let connector = kafka_connector_fixture(TransferLifetime::Finite, Some(2));
    let ctx = build_provider_context(connector, &sink_url, policy).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();

    driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    let sig = tokio::time::timeout(Duration::from_secs(2), sig_rx.recv())
        .await
        .expect("Completed signal received")
        .unwrap();
    assert_eq!(
        sig,
        DataplaneSignal::Completed {
            transfer_process_id: Urn::from_str(TP_URN).unwrap(),
        }
    );

    // Exactly 1 message was delivered and committed; the second remains unconsumed.
    tokio::time::sleep(Duration::from_millis(40)).await;
    assert_eq!(sink.deliveries.lock().unwrap().len(), 1);
    assert_eq!(
        broker.committed_offsets(),
        vec![("telemetry.v1".to_string(), 0, 0)]
    );
}

#[tokio::test]
async fn kafka_relay_transient_sink_failures_retry_and_emit_failed_when_max_retries_exceeded() {
    let (sink_url, sink) = spawn_http_sink(StatusCode::SERVICE_UNAVAILABLE).await;
    let broker = MockKafkaBroker::new(vec![KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 0,
        offset: 7,
        timestamp_ms: None,
        key: None,
        payload: br#"{"alert":true}"#.to_vec(),
    }]);

    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(8);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(
            Arc::new(KafkaLeaseManager::in_memory()),
            Arc::new(broker.clone()),
        )
        .with_signals(sig_tx)
        .with_tracker(Arc::new(DeliveryTracker::in_memory()))
        .with_allow_private_egress(true)
        .with_backoff_ms(vec![10, 10, 10]),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor);

    let policy = DeliveryPolicy {
        lifetime: TransferLifetime::Infinite,
        max_retries: 2,
        ..DeliveryPolicy::default()
    };
    let connector = kafka_connector_fixture(TransferLifetime::Infinite, Some(2));
    let ctx = build_provider_context(connector, &sink_url, policy).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();

    driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    let sig = tokio::time::timeout(Duration::from_secs(2), sig_rx.recv())
        .await
        .expect("Failed signal received")
        .unwrap();
    match sig {
        DataplaneSignal::Failed {
            transfer_process_id,
            code,
            ..
        } => {
            assert_eq!(transfer_process_id, Urn::from_str(TP_URN).unwrap());
            assert_eq!(code, "DATAPLANE_MAX_RETRIES_EXCEEDED");
        }
        other => panic!("expected Failed signal, got {other:?}"),
    }

    // 1 initial attempt + 2 retries = 3 HTTP attempts; 0 offsets committed!
    assert_eq!(sink.deliveries.lock().unwrap().len(), 3);
    assert!(broker.committed_offsets().is_empty());
}

#[tokio::test]
async fn kafka_relay_permanent_sink_rejection_emits_failed_immediately() {
    let (sink_url, sink) = spawn_http_sink(StatusCode::UNAUTHORIZED).await;
    let broker = MockKafkaBroker::new(vec![KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 0,
        offset: 0,
        timestamp_ms: None,
        key: None,
        payload: b"payload".to_vec(),
    }]);

    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(8);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(
            Arc::new(KafkaLeaseManager::in_memory()),
            Arc::new(broker.clone()),
        )
        .with_signals(sig_tx)
        .with_allow_private_egress(true)
        .with_backoff_ms(vec![10]),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor);

    let policy = DeliveryPolicy {
        lifetime: TransferLifetime::Infinite,
        max_retries: 3,
        ..DeliveryPolicy::default()
    };
    let connector = kafka_connector_fixture(TransferLifetime::Infinite, Some(3));
    let ctx = build_provider_context(connector, &sink_url, policy).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    let sig = tokio::time::timeout(Duration::from_secs(2), sig_rx.recv())
        .await
        .expect("Failed signal received")
        .unwrap();
    assert!(matches!(
        sig,
        DataplaneSignal::Failed { ref code, .. } if code == "DATAPLANE_UPSTREAM_REJECTED"
    ));
    assert_eq!(sink.deliveries.lock().unwrap().len(), 1);
    assert!(broker.committed_offsets().is_empty());
}

#[tokio::test]
async fn kafka_relay_blocks_ssrf_when_private_egress_disabled() {
    let (sink_url, sink) = spawn_http_sink(StatusCode::OK).await;
    let broker = MockKafkaBroker::new(vec![KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 0,
        offset: 0,
        timestamp_ms: None,
        key: None,
        payload: b"secret".to_vec(),
    }]);

    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(8);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(Arc::new(KafkaLeaseManager::in_memory()), Arc::new(broker))
            .with_signals(sig_tx)
            .with_allow_private_egress(false),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor);

    let connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    let ctx = build_provider_context(connector, &sink_url, DeliveryPolicy::default()).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    let sig = tokio::time::timeout(Duration::from_secs(2), sig_rx.recv())
        .await
        .expect("SSRF Failed signal received")
        .unwrap();
    assert!(matches!(
        sig,
        DataplaneSignal::Failed { ref code, .. } if code == "DATAPLANE_FORBIDDEN_TARGET"
    ));
    assert!(sink.deliveries.lock().unwrap().is_empty());
}

#[tokio::test]
async fn kafka_recovery_worker_reconciles_started_kafka_push_transfers() {
    let (sink_url, sink) = spawn_http_sink(StatusCode::OK).await;
    let broker = MockKafkaBroker::new(vec![KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 1,
        offset: 99,
        timestamp_ms: None,
        key: None,
        payload: br#"{"recovered":true}"#.to_vec(),
    }]);

    let model = dataplane_model_fixture(&sink_url, DeliveryPolicy::default());
    let mut transfers_repo = MockDataplaneTransfersRepo::new();
    transfers_repo
        .expect_get_all_dataplane_transfers()
        .returning(move |_, _, _, _| Ok(vec![model.clone()]));

    let transfers_repo_arc = Arc::new(transfers_repo);
    let mut repo_factory = MockDataplaneRepoTrait::new();
    repo_factory
        .expect_get_dataplane_transfers_repo()
        .returning(move || transfers_repo_arc.clone());

    let connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    let mut connector_facade = MockConnectorInstanceFacadeTrait::new();
    connector_facade
        .expect_get_instance_by_id()
        .returning(move |_| Ok(Some(connector.clone())));

    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(Arc::new(KafkaLeaseManager::in_memory()), Arc::new(broker))
            .with_allow_private_egress(true),
    );
    let recovery = KafkaRecovery::new(
        Arc::new(repo_factory),
        Arc::new(connector_facade),
        None,
        supervisor.clone(),
    );

    recovery.sweep_once().await;

    tokio::time::timeout(Duration::from_secs(2), async {
        while sink.deliveries.lock().unwrap().is_empty() {
            sink.notify.notified().await;
        }
    })
    .await
    .expect("recovered worker delivered record");

    assert_eq!(
        sink.deliveries.lock().unwrap()[0].body,
        br#"{"recovered":true}"#
    );
    supervisor.shutdown_all().await;
}

/// KafkaPubSubscriber fails fast with UnresolvedRuntimePlaceholder before touching the broker.
#[tokio::test]
async fn kafka_pub_subscriber_fails_fast_on_unresolved_runtime_placeholder() {
    let broker = MockKafkaBroker::new(vec![]);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(Arc::new(KafkaLeaseManager::in_memory()), Arc::new(broker))
            .with_allow_private_egress(true),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor.clone());

    let mut connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    connector.interaction = InteractionConfig::Push(PushLifecycle {
        lifetime: TransferLifetime::Infinite,
        max_retries: None,
        policy_cache_ttl_secs: None,
        subscribe: ProtocolSpec::Kafka(KafkaSpec {
            brokers: TemplateVecString::Value(vec!["127.0.0.1:9092".to_string()]),
            topic: "{{__RUNTIME_PARAMETER_{/kafka/missing_topic}__}}".to_string(),
            group_id: Some("ds-test-group".to_string()),
            ..Default::default()
        }),
        unsubscribe: None,
    });

    let ctx = build_provider_context(
        connector,
        "http://127.0.0.1:9999/sink",
        DeliveryPolicy::default(),
    )
    .await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();

    let err = driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .expect_err("unresolved runtime placeholder in KafkaSpec must fail fast");
    let msg = err.reason();
    assert!(
        msg.contains("Unresolved runtime placeholder")
            && msg.contains("subscribe.topic")
            && msg.contains("{{__RUNTIME_PARAMETER_{/kafka/missing_topic}__}}"),
        "unexpected error reason: {msg}"
    );
    assert!(!supervisor.is_running(DP_URN));
}

/// KafkaRecovery skips persisted transfers whose KafkaSpec retains unresolved placeholders.
#[tokio::test]
async fn kafka_recovery_worker_skips_transfer_with_unresolved_runtime_placeholder() {
    let broker = MockKafkaBroker::new(vec![]);
    let model = dataplane_model_fixture("http://127.0.0.1:9999/sink", DeliveryPolicy::default());
    let mut transfers_repo = MockDataplaneTransfersRepo::new();
    transfers_repo
        .expect_get_all_dataplane_transfers()
        .returning(move |_, _, _, _| Ok(vec![model.clone()]));
    let transfers_repo_arc = Arc::new(transfers_repo);
    let mut repo_factory = MockDataplaneRepoTrait::new();
    repo_factory
        .expect_get_dataplane_transfers_repo()
        .returning(move || transfers_repo_arc.clone());

    let mut connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    connector.interaction = InteractionConfig::Push(PushLifecycle {
        lifetime: TransferLifetime::Infinite,
        max_retries: None,
        policy_cache_ttl_secs: None,
        subscribe: ProtocolSpec::Kafka(KafkaSpec {
            brokers: TemplateVecString::Template("{{__RUNTIME_SECRET_{/kafka/brokers}__}}".into()),
            topic: "telemetry.v1".to_string(),
            ..Default::default()
        }),
        unsubscribe: None,
    });
    let mut connector_facade = MockConnectorInstanceFacadeTrait::new();
    connector_facade
        .expect_get_instance_by_id()
        .returning(move |_| Ok(Some(connector.clone())));

    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(Arc::new(KafkaLeaseManager::in_memory()), Arc::new(broker))
            .with_allow_private_egress(true),
    );
    let recovery = KafkaRecovery::new(
        Arc::new(repo_factory),
        Arc::new(connector_facade),
        None,
        supervisor.clone(),
    );

    recovery.sweep_once().await;
    assert!(!supervisor.is_running(DP_URN));
}

/// Real broker integration test (`Redpanda` / `Apache Kafka`).
/// Run with: `KAFKA_BROKERS=localhost:19092 cargo test -p dataplane --test engine redpanda_live -- --ignored`
#[tokio::test]
#[ignore]
async fn redpanda_live_kafka_push_end_to_end() {
    use rdkafka::config::ClientConfig;
    use rdkafka::producer::{FutureProducer, FutureRecord};

    let brokers = std::env::var("KAFKA_BROKERS").unwrap_or_else(|_| "127.0.0.1:19092".to_string());
    let topic = format!("eunomia-it-{}", uuid::Uuid::new_v4().simple());
    let (sink_url, sink) = spawn_http_sink(StatusCode::OK).await;

    let producer: FutureProducer = ClientConfig::new()
        .set("bootstrap.servers", &brokers)
        .create()
        .expect("build Kafka producer");
    producer
        .send(
            FutureRecord::to(&topic)
                .key("k-1")
                .payload(r#"{"live":true}"#),
            Duration::from_secs(5),
        )
        .await
        .expect("produce initial message");

    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(
            Arc::new(KafkaLeaseManager::in_memory()),
            Arc::new(RdkafkaConsumerFactory::new()),
        )
        .with_allow_private_egress(true),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor.clone());

    let mut connector = kafka_connector_fixture(TransferLifetime::Infinite, Some(2));
    connector.interaction = InteractionConfig::Push(PushLifecycle {
        lifetime: TransferLifetime::Infinite,
        max_retries: Some(2),
        policy_cache_ttl_secs: None,
        subscribe: ProtocolSpec::Kafka(KafkaSpec {
            brokers: TemplateVecString::Value(vec![brokers]),
            topic: topic.clone(),
            auto_offset_reset: KafkaOffsetReset::Earliest,
            ..Default::default()
        }),
        unsubscribe: None,
    });

    let ctx = build_provider_context(connector, &sink_url, DeliveryPolicy::default()).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    let started = driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .expect("live subscribe succeeds");

    tokio::time::timeout(Duration::from_secs(10), async {
        while sink.deliveries.lock().unwrap().is_empty() {
            sink.notify.notified().await;
        }
    })
    .await
    .expect("live Redpanda message relayed to HTTP sink");

    assert_eq!(sink.deliveries.lock().unwrap()[0].body, br#"{"live":true}"#);
    driver
        .subscriber
        .as_ref()
        .unwrap()
        .unsubscribe(&started)
        .await
        .unwrap();
}

/// Unique per-worker ownership tokens prevent a stale cancelled worker from releasing its
/// successor's lease on the same replica, and the default TTL/renew cadence is 45 s / 10 s.
#[tokio::test]
async fn kafka_lease_owner_token_isolates_same_replica_successor_and_uses_45s_default_ttl() {
    assert_eq!(DEFAULT_KAFKA_LEASE_TTL_MS, 45_000);
    let default_lease = KafkaLeaseManager::in_memory();
    assert_eq!(default_lease.renew_interval(), Duration::from_secs(10));

    let lease = KafkaLeaseManager::in_memory().with_replica_id("replica-a");
    let tok_1 = lease.mint_owner_token();
    let tok_2 = lease.mint_owner_token();
    assert_ne!(tok_1, tok_2);

    assert!(lease.acquire_for(DP_URN, &tok_1).await);
    assert!(!lease.acquire_for(DP_URN, &tok_2).await);

    // Worker 1 stops cleanly, allowing Worker 2 on the same replica to acquire the lease.
    lease.release_for(DP_URN, &tok_1).await;
    assert!(lease.acquire_for(DP_URN, &tok_2).await);

    // A delayed cleanup call from Worker 1 must NOT release Worker 2's active lease.
    lease.release_for(DP_URN, &tok_1).await;
    assert_eq!(
        lease.renew_for(DP_URN, &tok_2).await,
        LeaseRenewOutcome::Renewed
    );
    assert!(!lease.acquire_for(DP_URN, &tok_1).await);
}

#[derive(Default)]
struct ScriptedLeaseBackend {
    fail_acquire: std::sync::atomic::AtomicBool,
    owner: Mutex<Option<String>>,
    renew_outcomes: Mutex<VecDeque<LeaseRenewOutcome>>,
    renew_notified: Notify,
}

#[async_trait::async_trait]
impl LeaseBackendTrait for ScriptedLeaseBackend {
    async fn acquire(&self, _dp_id: &str, owner_token: &str, _ttl_ms: u64) -> bool {
        if self.fail_acquire.load(std::sync::atomic::Ordering::SeqCst) {
            return false;
        }
        let mut g = self.owner.lock().unwrap();
        match g.as_deref() {
            None => {
                *g = Some(owner_token.to_string());
                true
            }
            Some(cur) if cur == owner_token => true,
            Some(_) => false,
        }
    }

    async fn renew(&self, _dp_id: &str, owner_token: &str, _ttl_ms: u64) -> LeaseRenewOutcome {
        let out = self
            .renew_outcomes
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(|| {
                let g = self.owner.lock().unwrap();
                if g.as_deref() == Some(owner_token) {
                    LeaseRenewOutcome::Renewed
                } else {
                    LeaseRenewOutcome::LostOwnership
                }
            });
        self.renew_notified.notify_waiters();
        out
    }

    async fn release(&self, _dp_id: &str, owner_token: &str) {
        let mut g = self.owner.lock().unwrap();
        if g.as_deref() == Some(owner_token) {
            *g = None;
        }
    }
}

/// A single transient Redis lease error is tolerated, whereas two consecutive Redis errors stop
/// the worker and a failed acquire fails closed (no split-brain fallback to memory).
#[tokio::test]
async fn kafka_relay_tolerates_single_lease_backend_glitch_and_stops_after_two_consecutive_errors()
{
    let backend = Arc::new(ScriptedLeaseBackend::default());
    backend
        .fail_acquire
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let lease = Arc::new(KafkaLeaseManager::with_backend(backend.clone()).with_ttl_ms(90));

    // When backend acquire fails, it fails closed instead of falling back to local memory.
    assert!(!lease.acquire(DP_URN).await);
    backend
        .fail_acquire
        .store(false, std::sync::atomic::Ordering::SeqCst);

    // Script: 1 transient error -> 1 healthy renewal -> 2 consecutive errors (must stop!).
    *backend.renew_outcomes.lock().unwrap() = VecDeque::from(vec![
        LeaseRenewOutcome::BackendError,
        LeaseRenewOutcome::Renewed,
        LeaseRenewOutcome::BackendError,
        LeaseRenewOutcome::BackendError,
    ]);

    let (sink_url, _sink) = spawn_http_sink(StatusCode::OK).await;
    let broker = MockKafkaBroker::new(vec![]);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(lease, Arc::new(broker)).with_allow_private_egress(true),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor.clone());
    let connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    let ctx = build_provider_context(connector, &sink_url, DeliveryPolicy::default()).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    // Wait until the first two scripted renewals (BackendError, Renewed) have run: still alive!
    tokio::time::timeout(Duration::from_secs(2), async {
        while backend.renew_outcomes.lock().unwrap().len() > 2 {
            backend.renew_notified.notified().await;
        }
    })
    .await
    .unwrap();
    assert!(supervisor.is_running(DP_URN));

    // Wait for the two consecutive BackendErrors to drain and stop the worker cleanly.
    tokio::time::timeout(Duration::from_secs(2), async {
        while supervisor.is_running(DP_URN) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("worker must stop after 2 consecutive lease backend errors");
}

/// Slow HTTP sink deliveries (> 2.5x lease TTL) continue renewing the lease inside `post_record`
/// so no sibling replica steals ownership mid-flight.
#[tokio::test]
async fn kafka_relay_renews_lease_during_slow_sink_post_exceeding_lease_ttl() {
    let deliveries = Arc::new(Mutex::new(0usize));
    let deliveries_route = deliveries.clone();
    let in_flight = Arc::new(Notify::new());
    let in_flight_route = in_flight.clone();
    let app = Router::new().route(
        "/slow-sink",
        post(move || {
            let d = deliveries_route.clone();
            let n = in_flight_route.clone();
            async move {
                n.notify_waiters();
                tokio::time::sleep(Duration::from_millis(180)).await;
                *d.lock().unwrap() += 1;
                StatusCode::OK
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    let sink_url = format!("http://{addr}/slow-sink");

    // Shared lease backend with 60 ms TTL (renew every 20 ms) while POST takes 180 ms!
    let shared_lease = Arc::new(KafkaLeaseManager::in_memory().with_ttl_ms(60));
    let broker = MockKafkaBroker::new(vec![KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 0,
        offset: 5,
        timestamp_ms: None,
        key: None,
        payload: br#"{"slow":true}"#.to_vec(),
    }]);

    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(shared_lease.clone(), Arc::new(broker.clone()))
            .with_allow_private_egress(true),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor.clone());
    let connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    let ctx = build_provider_context(connector, &sink_url, DeliveryPolicy::default()).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    let started = driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    tokio::time::timeout(Duration::from_secs(1), in_flight.notified())
        .await
        .unwrap();
    // Sleep past 2 full TTL windows (130 ms > 2 * 60 ms) while POST is still blocked:
    // lease heartbeats inside `post_record_with_heartbeats` must keep the lease alive!
    tokio::time::sleep(Duration::from_millis(130)).await;
    let challenger_token = shared_lease.mint_owner_token();
    assert!(
        !shared_lease.acquire_for(DP_URN, &challenger_token).await,
        "sibling replica must not steal lease during slow in-flight sink POST"
    );

    tokio::time::timeout(Duration::from_secs(2), async {
        while broker.committed_offsets().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("slow sink delivery completed and committed offset");
    assert_eq!(*deliveries.lock().unwrap(), 1);

    driver
        .subscriber
        .as_ref()
        .unwrap()
        .unsubscribe(&started)
        .await
        .unwrap();
}

/// Cross-replica stop: when `DataplaneTransferService` reports `Stopped` or `Terminated`, the local
/// worker exits cleanly, flushes the last offset with `CommitMode::Sync`, and releases its lease.
#[tokio::test]
async fn kafka_relay_stops_cross_replica_when_transfer_leaves_started_and_flushes_sync_commit() {
    let (sink_url, sink) = spawn_http_sink(StatusCode::OK).await;
    let broker = MockKafkaBroker::new(vec![KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 0,
        offset: 11,
        timestamp_ms: None,
        key: None,
        payload: br#"{"msg":11}"#.to_vec(),
    }]);

    let live_state = Arc::new(Mutex::new(TransferState::Started));
    let state_for_svc = live_state.clone();
    let sink_for_svc = sink_url.clone();
    let mut transfer_svc = MockDataplaneTransferServiceTrait::new();
    transfer_svc.expect_get_one().returning(move |_, _| {
        let mut model = dataplane_model_fixture(&sink_for_svc, DeliveryPolicy::default());
        model.state = state_for_svc.lock().unwrap().clone();
        Ok(DataplaneTransferDto {
            inner: model,
            fields: Default::default(),
            logs: vec![],
        })
    });

    let lease = Arc::new(KafkaLeaseManager::in_memory().with_ttl_ms(120));
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(lease.clone(), Arc::new(broker.clone()))
            .with_transfer_service(Arc::new(transfer_svc))
            .with_state_check_interval(Duration::from_millis(25))
            .with_allow_private_egress(true),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor.clone());
    let connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    let ctx = build_provider_context(connector, &sink_url, DeliveryPolicy::default()).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    tokio::time::timeout(Duration::from_secs(2), async {
        while sink.deliveries.lock().unwrap().is_empty() {
            sink.notify.notified().await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;

    // Simulate another replica processing DSP TransferSuspensionMessage -> TransferState::Stopped.
    *live_state.lock().unwrap() = TransferState::Stopped;

    tokio::time::timeout(Duration::from_secs(2), async {
        while supervisor.is_running(DP_URN) {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await
    .expect("worker must stop automatically on cross-replica Stopped state");

    // Verify clean exit flushed a final synchronous offset commit and released the lease.
    let commits = broker.committed_with_mode();
    assert!(
        commits
            .iter()
            .any(|(t, p, o, sync)| t == "telemetry.v1" && *p == 0 && *o == 11 && *sync),
        "clean exit must flush final offset with sync=true, got {commits:?}"
    );
    assert!(lease.acquire(DP_URN).await);
}

/// `KafkaRecovery::sweep_once` iterates cursor pages past the single-page limit so >500
/// concurrent `STARTED` Kafka push transfers are all resumed.
#[tokio::test]
async fn kafka_recovery_worker_paginates_across_multiple_cursor_pages() {
    let (sink_url, _sink) = spawn_http_sink(StatusCode::OK).await;
    let broker = MockKafkaBroker::new(vec![]);

    let base_ts = chrono::Utc::now();
    let all_models: Vec<dataplane_transfers::Model> = (0..5)
        .map(|idx| {
            let mut m = dataplane_model_fixture(&sink_url, DeliveryPolicy::default());
            m.id = format!("urn:dataplane-transfer:kafka-page-{idx}");
            m.transfer_process_id = format!("urn:transfer-process:kafka-page-{idx}");
            // Share identical timestamps across items 0..3 to verify composite cursor tie-breaking!
            m.created_at =
                (base_ts + chrono::Duration::seconds(if idx < 3 { 0 } else { 1 })).into();
            m
        })
        .collect();

    let pages_queried = Arc::new(Mutex::new(Vec::new()));
    let pages_capture = pages_queried.clone();
    let models_for_repo = all_models.clone();
    let mut transfers_repo = MockDataplaneTransfersRepo::new();
    transfers_repo
        .expect_get_all_dataplane_transfers()
        .returning(move |_, _, page, _| {
            pages_capture.lock().unwrap().push(page.cursor.clone());
            let start = match &page.cursor {
                None => 0,
                Some(cur) => {
                    let decoded = ymir_data::paginated_spec::Cursor::decode(cur).unwrap();
                    let last_id = decoded.id;
                    models_for_repo
                        .iter()
                        .position(|m| m.id == last_id)
                        .map(|i| i + 1)
                        .unwrap_or(models_for_repo.len())
                }
            };
            let end = (start + usize::try_from(page.limit).unwrap()).min(models_for_repo.len());
            Ok(models_for_repo[start..end].to_vec())
        });

    let transfers_repo_arc = Arc::new(transfers_repo);
    let mut repo_factory = MockDataplaneRepoTrait::new();
    repo_factory
        .expect_get_dataplane_transfers_repo()
        .returning(move || transfers_repo_arc.clone());

    let connector = kafka_connector_fixture(TransferLifetime::Infinite, None);
    let mut connector_facade = MockConnectorInstanceFacadeTrait::new();
    connector_facade
        .expect_get_instance_by_id()
        .returning(move |_| Ok(Some(connector.clone())));

    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(Arc::new(KafkaLeaseManager::in_memory()), Arc::new(broker))
            .with_allow_private_egress(true),
    );
    let recovery = KafkaRecovery::new(
        Arc::new(repo_factory),
        Arc::new(connector_facade),
        None,
        supervisor.clone(),
    )
    .with_page_size(2);

    recovery.sweep_once().await;

    assert_eq!(
        pages_queried.lock().unwrap().len(),
        3,
        "5 items with page_size=2 must traverse 3 cursor pages"
    );
    for idx in 0..5 {
        let id = format!("urn:dataplane-transfer:kafka-page-{idx}");
        assert!(supervisor.is_running(&id), "missing worker for {id}");
    }
    supervisor.shutdown_all().await;
}

/// `KafkaRelayWorker` commits `FINITE` deliveries with `CommitMode::Sync`, redacts query secrets
/// from `sink_url`, and batches both `TransferEvent`s and telemetry envelopes via `ProxyAuditWorker`.
#[tokio::test]
async fn kafka_relay_routes_redacted_events_through_audit_worker_and_commits_finite_sync() {
    use dataplane::data::repo::transfer_event::MockTransferEventRepo;
    use dataplane::data::sea_orm::orm::transfer_event::NewTransferEvent;
    use tokio_util::sync::CancellationToken;
    use ymir_module_loader::BackgroundWorker;

    let (base_sink_url, _sink) = spawn_http_sink(StatusCode::OK).await;
    let secret_sink_url =
        format!("{base_sink_url}?api_key=TOP_SECRET_999&sig=PRIVATE_HMAC&channel=fast");
    let broker = MockKafkaBroker::new(vec![KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 0,
        offset: 0,
        timestamp_ms: None,
        key: None,
        payload: br#"{"finite":true}"#.to_vec(),
    }]);

    let captured_batches: Arc<Mutex<Vec<NewTransferEvent>>> = Arc::new(Mutex::new(Vec::new()));
    let captured_for_repo = captured_batches.clone();
    let mut events_repo = MockTransferEventRepo::new();
    events_repo
        .expect_create_transfer_events_batch()
        .returning(move |batch| {
            captured_for_repo
                .lock()
                .unwrap()
                .extend(batch.iter().cloned());
            Ok(())
        });
    let events_repo_arc = Arc::new(events_repo);
    let mut repo_factory = MockDataplaneRepoTrait::new();
    repo_factory
        .expect_get_transfer_events_repo()
        .returning(move || events_repo_arc.clone());

    let (audit_tx, audit_worker) = ProxyAuditWorker::open(Arc::new(repo_factory), 64);
    let audit_cancel = CancellationToken::new();
    let audit_cancel_child = audit_cancel.child_token();
    let audit_handle = tokio::spawn(async move {
        Box::new(audit_worker)
            .run(audit_cancel_child)
            .await
            .unwrap();
    });

    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(4);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(
            Arc::new(KafkaLeaseManager::in_memory()),
            Arc::new(broker.clone()),
        )
        .with_audit_sender(audit_tx)
        .with_signals(sig_tx)
        .with_allow_private_egress(true),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor);

    let policy = DeliveryPolicy {
        lifetime: TransferLifetime::Finite,
        max_retries: 1,
        ..DeliveryPolicy::default()
    };
    let connector = kafka_connector_fixture(TransferLifetime::Finite, Some(1));
    let ctx = build_provider_context(connector, &secret_sink_url, policy).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    driver
        .subscriber
        .as_ref()
        .unwrap()
        .subscribe(&ctx)
        .await
        .unwrap();

    let sig = tokio::time::timeout(Duration::from_secs(2), sig_rx.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(sig, DataplaneSignal::Completed { .. }));

    assert_eq!(
        broker.committed_with_mode(),
        vec![("telemetry.v1".to_string(), 0, 0, true)],
        "FINITE delivery must commit synchronously (sync=true)"
    );

    audit_cancel.cancel();
    audit_handle.await.unwrap();

    let events = captured_batches.lock().unwrap().clone();
    assert_eq!(events.len(), 1);
    let ev = &events[0];
    let serialized = format!("{} {}", ev.message, ev.data.as_ref().unwrap());
    assert!(
        !serialized.contains("TOP_SECRET_999") && !serialized.contains("PRIVATE_HMAC"),
        "TransferEvent must never leak query secrets from sink_url: {serialized}"
    );
    assert!(
        serialized.contains("channel=fast") && serialized.contains("REDACTED"),
        "non-sensitive params must be preserved while secrets are redacted: {serialized}"
    );
}

/// Three records relayed under `constraints` with one retry: the signal that ended the relay, how
/// many records reached the sink and the last offset committed.
async fn relay_under(constraints: Vec<OdrlConstraint>) -> (DataplaneSignal, usize, Option<i64>) {
    let (sink_url, sink) = spawn_http_sink(StatusCode::OK).await;
    let records = (0..3).map(|offset| KafkaRecord {
        topic: "telemetry.v1".to_string(),
        partition: 0,
        offset,
        timestamp_ms: None,
        key: None,
        payload: b"reading".to_vec(),
    });
    let broker = MockKafkaBroker::new(records.collect());
    let (sig_tx, mut sig_rx) = DataplaneSignalSender::open(8);
    let supervisor = Arc::new(
        KafkaRelaySupervisor::new(
            Arc::new(KafkaLeaseManager::in_memory()),
            Arc::new(broker.clone()),
        )
        .with_signals(sig_tx)
        .with_gate(Some(Arc::new(gate_over(constraints).0)))
        .with_allow_private_egress(true)
        .with_backoff_ms(vec![10]),
    );
    let factory = DataplaneDriverFactory::new().with_kafka_supervisor(supervisor);
    let policy = DeliveryPolicy {
        lifetime: TransferLifetime::Infinite,
        max_retries: 1,
        ..DeliveryPolicy::default()
    };
    let connector = kafka_connector_fixture(TransferLifetime::Infinite, Some(1));
    let ctx = build_provider_context(connector, &sink_url, policy).await;
    let driver = factory.get_or_create_driver(&ctx).unwrap();
    let ctx = driver
        .proxy_configurator
        .configure_proxy(&ctx)
        .await
        .unwrap();
    let subscriber = driver.subscriber.as_ref().unwrap();
    subscriber.subscribe(&ctx).await.unwrap();

    let signal = tokio::time::timeout(Duration::from_secs(2), sig_rx.recv())
        .await
        .expect("the relay ends with a signal")
        .unwrap();
    let delivered = sink.deliveries.lock().unwrap().len();
    let committed = broker.committed_offsets().iter().map(|c| c.2).max();
    (signal, delivered, committed)
}

/// Each record is a use: past the count the relay stops and the uses are signalled as exhausted.
#[tokio::test]
async fn kafka_relay_counts_each_record_as_a_use() {
    let (signal, delivered, committed) =
        relay_under(vec![OdrlConstraint::atomic("odrl:count", "odrl:lteq", 2)]).await;
    assert_eq!(
        signal,
        DataplaneSignal::UsesExhausted {
            transfer_process_id: Urn::from_str(TP_URN).unwrap(),
            agreement_id: "urn:agreement:gold".into(),
        }
    );
    assert_eq!((delivered, committed), (2, Some(1)));
}

/// A denied record is never delivered nor committed; the transfer fails once out of retries.
#[tokio::test]
async fn kafka_relay_denies_what_the_agreement_does_not_permit() {
    for term in [
        OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2020-01-01"),
        OdrlConstraint::atomic("eunomia:participant", "odrl:eq", "did:web:someone-else"),
    ] {
        let (signal, delivered, committed) = relay_under(vec![term]).await;
        assert!(
            matches!(signal, DataplaneSignal::Failed { ref code, .. } if code == "DATAPLANE_POLICY_DENIED"),
            "{signal:?}"
        );
        assert_eq!((delivered, committed), (0, None));
    }
}

/// The options of the connector reach `librdkafka` with the names it knows.
#[test]
fn kafka_options_are_written_for_librdkafka() {
    for (mechanism, written) in [
        (KafkaSaslMechanism::Plain, "PLAIN"),
        (KafkaSaslMechanism::ScramSha256, "SCRAM-SHA-256"),
        (KafkaSaslMechanism::ScramSha512, "SCRAM-SHA-512"),
        (KafkaSaslMechanism::Oauthbearer, "OAUTHBEARER"),
    ] {
        assert_eq!(mechanism.as_rdkafka_str(), written);
    }
    assert_eq!(KafkaOffsetReset::Latest.as_rdkafka_str(), "latest");
    assert_eq!(KafkaOffsetReset::Earliest.as_rdkafka_str(), "earliest");
    assert_eq!(KafkaSecurityProtocol::SaslSsl.as_rdkafka_str(), "SASL_SSL");
}
