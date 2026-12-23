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

//! End-to-end OTLP export and distributed `trace_id` correlation against `observability.yaml`.
//! Run `docker compose -f deployment/dev/docker-compose.observability.yaml up -d` before `--ignored`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use opentelemetry::propagation::TextMapPropagator as _;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use ymir_client::http_client;
use ymir_client::ClientExt;
use ymir_http::telemetry::{Telemetry, TraceParent};

const SERVICE: &str = "otlp-export-smoke";

/// Exports nested and W3C-propagated spans to Jaeger under one continuous `trace_id`.
#[tokio::test]
#[ignore = "needs the dev observability stack"]
async fn spans_reach_jaeger_with_continuous_distributed_trace_id() {
    let endpoint = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:4317".to_string());
    let jaeger_base =
        std::env::var("JAEGER_QUERY_URL").unwrap_or_else(|_| "http://127.0.0.1:16686".to_string());
    std::env::set_var("OTEL_EXPORTER_OTLP_ENDPOINT", &endpoint);

    let telemetry = Telemetry::init(SERVICE, env!("CARGO_PKG_VERSION"));

    let (traceparent, expected_trace_id) = {
        let root = tracing::info_span!(
            "dsp.negotiation.request",
            agreement.id = "urn:agreement:trl6-smoke",
            dataset.id = "urn:dataset:trl6-smoke"
        );
        let _root_guard = root.enter();

        let child = tracing::info_span!(
            "dsp.transfer.start",
            transfer.id = "urn:transfer-process:trl6-smoke"
        );
        let _child_guard = child.enter();
        tracing::info!("transfer started inside negotiation trace");

        let tp = TraceParent::current().expect("sampled OTLP span must emit W3C traceparent");
        let parsed = TraceParent::parse_context(&tp).expect("traceparent must parse");
        (tp, parsed.trace_id().to_string())
    };

    // Simulate cross-process HTTP/dataplane hop restoring the remote W3C `traceparent` header.
    {
        let carrier = HashMap::from([("traceparent".to_string(), traceparent.clone())]);
        let remote_cx = TraceContextPropagator::new().extract(&carrier);
        let hop = tracing::info_span!("dataplane.proxy.forward", http.status_code = 200);
        let _ = hop.set_parent(remote_cx);
        let _hop_guard = hop.enter();
        let hop_tp = TraceParent::current().expect("propagated hop keeps traceparent");
        let hop_ctx = TraceParent::parse_context(&hop_tp).expect("hop traceparent must parse");
        assert_eq!(hop_ctx.trace_id().to_string(), expected_trace_id);
        tracing::info!("forwarded payload under same distributed trace_id");
    }

    // Simulate asynchronous outbox webhook delivery linked back to the originating trace.
    {
        let async_delivery = tracing::info_span!("events.webhook.deliver");
        TraceParent::link(&async_delivery, Some(traceparent.as_str()));
        async_delivery.in_scope(|| tracing::info!("delivered signed event webhook"));
    }

    telemetry.shutdown();

    let trace_url = format!("{jaeger_base}/api/traces/{expected_trace_id}");
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let Ok(found) = http_client()
            .get_json::<serde_json::Value>(&trace_url, None)
            .await
        else {
            continue;
        };
        let Some(trace) = found["data"].as_array().and_then(|arr| arr.first()) else {
            continue;
        };
        assert_eq!(
            trace["traceID"].as_str(),
            Some(expected_trace_id.as_str()),
            "Jaeger traceID must match W3C traceparent trace_id"
        );
        let Some(spans) = trace["spans"].as_array() else {
            continue;
        };
        let ops: HashSet<&str> = spans
            .iter()
            .filter_map(|s| s["operationName"].as_str())
            .collect();
        if ops.contains("dsp.negotiation.request")
            && ops.contains("dsp.transfer.start")
            && ops.contains("dataplane.proxy.forward")
        {
            let child_refs = spans
                .iter()
                .filter(|s| {
                    matches!(
                        s["operationName"].as_str(),
                        Some("dsp.transfer.start" | "dataplane.proxy.forward")
                    )
                })
                .all(|s| {
                    s["references"].as_array().is_some_and(|refs| {
                        refs.iter().any(|r| {
                            r["refType"].as_str() == Some("CHILD_OF")
                                && r["traceID"].as_str() == Some(expected_trace_id.as_str())
                        })
                    })
                });
            assert!(
                child_refs,
                "child and propagated spans must carry CHILD_OF references to {expected_trace_id}"
            );
            return;
        }
    }
    panic!("correlated trace {expected_trace_id} for {SERVICE} did not reach Jaeger in time");
}
