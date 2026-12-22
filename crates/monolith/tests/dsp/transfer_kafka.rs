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

//! End-to-end DSP Kafka PUSH relay (`INFINITE` with `SUSPEND`/`RESUME` offset continuity +
//! `TERMINATE`, and `FINITE` auto-completion) against a live Kafka/Redpanda broker (`KAFKA_BROKERS`).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use common_dsp::eunomia::{
    EUNOMIA_CATALOG_CONTEXT_URL, EUNOMIA_CONNECTOR_CONTEXT_URL, EUNOMIA_CONTEXT_URL,
};
use rdkafka::config::ClientConfig;
use rdkafka::producer::{FutureProducer, FutureRecord};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::negotiation::negotiate_to_finalized;
use crate::support::dataspace::{Dataspace, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::transfer::{process_id_by_provider_pid, wait_for_dsp_state};

#[derive(Clone, Debug)]
struct CapturedRecord {
    topic: String,
    offset: String,
    key: Option<String>,
    payload: Value,
}

fn kafka_brokers() -> String {
    std::env::var("KAFKA_BROKERS").unwrap_or_else(|_| "127.0.0.1:19092".to_string())
}

fn build_producer(brokers: &str) -> FutureProducer {
    ClientConfig::new()
        .set("bootstrap.servers", brokers)
        .set("message.timeout.ms", "5000")
        .create()
        .expect("create rdkafka FutureProducer")
}

/// DSP Kafka PUSH `INFINITE` relays records with `X-Kafka-*` headers, halts during `SUSPENDED`,
/// resumes from the committed offset without duplicates, rejects `NoOp` HTTP proxy calls with `403`,
/// and stops on `TERMINATE`.
#[tokio::test]
#[ignore = "needs DATABASE_URL, REDIS_URL and KAFKA_BROKERS"]
async fn kafka_push_infinite_relays_suspends_resumes_without_duplicates_and_terminates() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let brokers = kafka_brokers();
    let producer = build_producer(&brokers);
    let topic = format!("eunomia.test.inf.{}", Uuid::new_v4().simple());

    let sink_records: Arc<Mutex<Vec<CapturedRecord>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_cl = sink_records.clone();
    let sink_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sink_addr = sink_listener.local_addr().unwrap();
    let sink_task = tokio::spawn(async move {
        let app = Router::new().route(
            "/kafka-sink",
            post(move |headers: HeaderMap, Json(payload): Json<Value>| {
                let sink_cl = sink_cl.clone();
                async move {
                    let rec = CapturedRecord {
                        topic: headers
                            .get("x-kafka-topic")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or_default()
                            .to_string(),
                        offset: headers
                            .get("x-kafka-offset")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or_default()
                            .to_string(),
                        key: headers
                            .get("x-kafka-key")
                            .and_then(|v| v.to_str().ok())
                            .map(str::to_string),
                        payload,
                    };
                    sink_cl.lock().unwrap().push(rec);
                    StatusCode::OK
                }
            }),
        );
        let _ = axum::serve(sink_listener, app).await;
    });

    // Pre-produce 2 records before starting the `EARLIEST` Kafka transfer so the topic exists.
    for seq in [1, 2] {
        let key = format!("sensor-{seq}");
        let body = serde_json::to_string(&json!({"seq": seq})).unwrap();
        producer
            .send(
                FutureRecord::to(&topic).key(&key).payload(&body),
                Duration::from_secs(5),
            )
            .await
            .expect("produce initial Kafka record");
    }

    let ds = Dataspace::start().await;
    let negotiated = negotiate_to_finalized(&ds).await;
    let (provider, consumer) = (&ds.provider, &ds.consumer);
    let svc = provider
        .get("/api/v1/catalog-agent/data-services/main")
        .await;

    let dist = provider
        .post(
            "/api/v1/catalog-agent/distributions",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Distribution",
                "title": {"en": "Kafka Telemetry"},
                "accessService": [svc["@id"]],
                "ofDataset": negotiated.offer.dataset_id,
                "format": "http+push"
            }),
        )
        .await;

    let broker_list: Vec<&str> = brokers.split(',').collect();
    provider
        .post(
            "/api/v1/connector/templates",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorTemplate",
                "name": "kafka-inf-push",
                "version": "1.0",
                "authentication": {"type": "NO_AUTH"},
                "interaction": {
                    "mode": "PUSH",
                    "lifetime": "INFINITE",
                    "subscribe": {
                        "protocol": "KAFKA",
                        "brokers": "{{__BROKERS__}}",
                        "topic": "{{__TOPIC__}}",
                        "securityProtocol": "PLAINTEXT",
                        "autoOffsetReset": "EARLIEST"
                    }
                },
                "parameters": [
                    {"paramType": "VEC<STRING>", "name": "BROKERS", "title": "Brokers", "required": true},
                    {"paramType": "STRING", "name": "TOPIC", "title": "Topic", "required": true}
                ]
            }),
        )
        .await;
    provider
        .post(
            "/api/v1/connector/instances",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorInstance",
                "templateName": "kafka-inf-push",
                "templateVersion": "1.0",
                "distributionId": dist["@id"],
                "parameters": {
                    "BROKERS": broker_list,
                    "TOPIC": topic
                }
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
                    "endpoint": format!("http://{sink_addr}/kafka-sink")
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

    let provider_dp = provider
        .get(&format!(
            "/api/v1/transfer-agent/dataplane/dataplane-processes/transfer-process/{}",
            provider_id.as_str().unwrap()
        ))
        .await;
    let dp_id = provider_dp["id"].as_str().unwrap();

    // P0-3 check on live Kafka dataplane: `NoOp` HTTP proxy rejects POST with `403 Forbidden`.
    let (noop_code, _) = provider
        .post_dsp(
            &format!("/dataplane/proxy/{dp_id}"),
            TO_PROVIDER,
            &json!({}),
        )
        .await;
    assert_eq!(noop_code, 403);

    // Wait for offsets 0 and 1 to arrive at consumer sink.
    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if sink_records.lock().unwrap().len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("receive initial 2 Kafka records");

    {
        let recs = sink_records.lock().unwrap();
        assert_eq!(recs[0].topic, topic);
        assert_eq!(recs[0].offset, "0");
        assert_eq!(recs[0].key.as_deref(), Some("sensor-1"));
        assert_eq!(recs[1].offset, "1");
        assert_eq!(recs[1].payload["seq"], 2);
    }

    // Suspend -> produce record #3 while paused -> Resume -> assert offset 2 arrives with zero duplicates!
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

    producer
        .send(
            FutureRecord::to(&topic)
                .key("sensor-3")
                .payload(&serde_json::to_string(&json!({"seq": 3})).unwrap()),
            Duration::from_secs(5),
        )
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(sink_records.lock().unwrap().len(), 2);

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

    tokio::time::timeout(Duration::from_secs(12), async {
        loop {
            if sink_records.lock().unwrap().len() >= 3 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("receive 3rd Kafka record after resume");

    assert_eq!(sink_records.lock().unwrap().len(), 3);
    assert_eq!(sink_records.lock().unwrap()[2].offset, "2");
    assert_eq!(sink_records.lock().unwrap()[2].payload["seq"], 3);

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

    sink_task.abort();
}

/// DSP Kafka PUSH `FINITE` delivers exactly one Kafka record, commits synchronously, and
/// transitions both Provider and Consumer to `COMPLETED`.
#[tokio::test]
#[ignore = "needs DATABASE_URL, REDIS_URL and KAFKA_BROKERS"]
async fn kafka_push_finite_auto_completes_both_participants_after_single_record() {
    assert!(std::env::var("REDIS_URL").is_ok(), "needs REDIS_URL");
    let brokers = kafka_brokers();
    let producer = build_producer(&brokers);
    let topic = format!("eunomia.test.fin.{}", Uuid::new_v4().simple());

    for seq in [1, 2] {
        producer
            .send(
                FutureRecord::to(&topic)
                    .key("k")
                    .payload(&serde_json::to_string(&json!({"seq": seq})).unwrap()),
                Duration::from_secs(5),
            )
            .await
            .unwrap();
    }

    let delivered = Arc::new(Mutex::new(Vec::<Value>::new()));
    let del_cl = delivered.clone();
    let sink_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sink_addr = sink_listener.local_addr().unwrap();
    let sink_task = tokio::spawn(async move {
        let app = Router::new().route(
            "/fin-sink",
            post(move |Json(payload): Json<Value>| {
                let del_cl = del_cl.clone();
                async move {
                    del_cl.lock().unwrap().push(payload);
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

    let dist = provider
        .post(
            "/api/v1/catalog-agent/distributions",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Distribution",
                "title": {"en": "Kafka Finite"},
                "accessService": [svc["@id"]],
                "ofDataset": negotiated.offer.dataset_id,
                "format": "http+push+finite"
            }),
        )
        .await;
    let broker_list: Vec<&str> = brokers.split(',').collect();
    provider
        .post(
            "/api/v1/connector/templates",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorTemplate",
                "name": "kafka-fin-push",
                "version": "1.0",
                "authentication": {"type": "NO_AUTH"},
                "interaction": {
                    "mode": "PUSH",
                    "lifetime": "FINITE",
                    "subscribe": {
                        "protocol": "KAFKA",
                        "brokers": "{{__BROKERS__}}",
                        "topic": "{{__TOPIC__}}",
                        "securityProtocol": "PLAINTEXT",
                        "autoOffsetReset": "EARLIEST"
                    }
                },
                "parameters": [
                    {"paramType": "VEC<STRING>", "name": "BROKERS", "title": "Brokers", "required": true},
                    {"paramType": "STRING", "name": "TOPIC", "title": "Topic", "required": true}
                ]
            }),
        )
        .await;
    provider
        .post(
            "/api/v1/connector/instances",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorInstance",
                "templateName": "kafka-fin-push",
                "templateVersion": "1.0",
                "distributionId": dist["@id"],
                "parameters": {"BROKERS": broker_list, "TOPIC": topic}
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
                "format": "http+push+finite",
                "providerAddress": provider.url("/dsp/current"),
                "dataAddress": {
                    "@type": "DataAddress",
                    "endpointType": "HTTP",
                    "endpoint": format!("http://{sink_addr}/fin-sink")
                }
            }),
        )
        .await;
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

    wait_for_dsp_state(provider, TO_PROVIDER, &provider_pid, "COMPLETED").await;
    wait_for_dsp_state(consumer, TO_CONSUMER, &consumer_pid, "COMPLETED").await;
    assert_eq!(delivered.lock().unwrap().len(), 1);
    assert_eq!(delivered.lock().unwrap()[0]["seq"], 1);

    sink_task.abort();
}
