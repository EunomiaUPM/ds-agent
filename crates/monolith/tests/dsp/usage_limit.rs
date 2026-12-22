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

//! A `count` limit on the agreement: the provider's dataplane serves the agreed uses, answers 410
//! after them, and the agreement ends FULFILLED with the transfer COMPLETED.

use std::sync::{Arc, Mutex};

use axum::routing::get;
use axum::{Json, Router};
use common_dsp::eunomia::{EUNOMIA_CONNECTOR_CONTEXT_URL, EUNOMIA_CONTEXT_URL};
use serde_json::json;
use tokio::net::TcpListener;

use crate::negotiation::negotiate_to_finalized_with;
use crate::support::dataspace::{Dataspace, PROVIDER_DID, TO_CONSUMER, TO_PROVIDER};
use crate::transfer::{
    local_proxy_endpoint, process_id_by_provider_pid, proxy_get, wait_for_dsp_state,
};

const TRANSFERS: &str = "/dsp/current/transfers";

/// Two uses agreed: two pulls reach the backend, the third is 410 and fulfils the agreement.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn the_pull_past_the_agreed_uses_is_gone_and_fulfils_the_agreement() {
    let hits = Arc::new(Mutex::new(0u32));
    let counted = hits.clone();
    let backend = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let backend_addr = backend.local_addr().unwrap();
    let backend_router = Router::new().route(
        "/weather",
        get(move || {
            let counted = counted.clone();
            async move {
                *counted.lock().unwrap() += 1;
                Json(json!({ "temperature": 22.5 }))
            }
        }),
    );
    let backend_task = tokio::spawn(async move {
        let _ = axum::serve(backend, backend_router).await;
    });

    let ds = Dataspace::start().await;
    let negotiated = negotiate_to_finalized_with(
        &ds,
        json!({
            "action": "use",
            "constraint": [{"leftOperand": "count", "operator": "lteq", "rightOperand": 2}]
        }),
    )
    .await;
    let (provider, consumer) = (&ds.provider, &ds.consumer);
    let agreement_id = negotiated.agreement["id"].as_str().unwrap().to_string();

    provider
        .post(
            "/api/v1/connector/templates",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorTemplate",
                "name": "weather-pull-counted",
                "version": "1.0",
                "authentication": {"type": "NO_AUTH"},
                "interaction": {
                    "mode": "PULL",
                    "lifetime": "INFINITE",
                    "dataAccess": {
                        "protocol": "HTTP",
                        "urlTemplate": "{{__ACCESS_URL__}}",
                        "method": ["GET"]
                    }
                },
                "parameters": [
                    {"paramType": "STRING", "name": "ACCESS_URL", "title": "Access URL", "required": true}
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
                "templateName": "weather-pull-counted",
                "templateVersion": "1.0",
                "distributionId": negotiated.offer.distribution_id,
                "parameters": {"ACCESS_URL": format!("http://{backend_addr}/weather")}
            }),
        )
        .await;

    let requested = consumer
        .post(
            &format!("{TRANSFERS}/rpc/setup-request"),
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferRequestMessage",
                "associatedAgentPeer": PROVIDER_DID,
                "agreementId": agreement_id,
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
    let provider_id = process_id_by_provider_pid(provider, &provider_pid).await;
    provider
        .post(
            &format!("{TRANSFERS}/rpc/setup-start"),
            json!({
                "@context": EUNOMIA_CONTEXT_URL,
                "@type": "RpcTransferStartMessage",
                "@id": provider_id,
            }),
        )
        .await;

    let (url, token) = local_proxy_endpoint(consumer, &consumer_id).await;
    for n in 1..=2 {
        let (status, body) = proxy_get(&url, token.as_deref()).await;
        assert_eq!(status, 200, "pull {n}: {body}");
    }
    let (status, body) = proxy_get(&url, token.as_deref()).await;
    assert_eq!(status, 410, "third pull: {body}");
    assert_eq!(*hits.lock().unwrap(), 2);

    // The completion reaches the consumer over DSP; the agreement is fulfilled after it.
    wait_for_dsp_state(provider, TO_PROVIDER, &provider_pid, "COMPLETED").await;
    wait_for_dsp_state(consumer, TO_CONSUMER, &consumer_pid, "COMPLETED").await;
    let mut agreement = json!(null);
    for _ in 0..50 {
        agreement = provider
            .get(&format!(
                "/api/v1/negotiation-agent/agreements/{agreement_id}"
            ))
            .await;
        if agreement["state"] == "FULFILLED" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(agreement["state"], "FULFILLED", "{agreement}");
    backend_task.abort();
}
