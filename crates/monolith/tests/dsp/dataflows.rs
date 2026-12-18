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

//! Another control plane transfers with our data plane over Data Plane Signaling: it opens the
//! flow, we serve the data under its agreement, and it hears when the uses run out.

use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use common::eunomia::EUNOMIA_CONNECTOR_CONTEXT_URL;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::negotiation::publish_offer;
use crate::support::auth_stub::StubAuth;
use crate::support::dataspace::{CONSUMER_DID, PROVIDER_DID};
use crate::support::participant::{Participant, ParticipantOptions};
use crate::transfer::proxy_get;

/// The agreement a control plane answers and the notices it heard.
#[derive(Clone, Default)]
struct ControlPlane {
    agreement: Arc<Mutex<Value>>,
    notices: Arc<Mutex<Vec<(String, String)>>>,
}

/// Serves `router` on a free port and answers its base URL.
async fn serve(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    url
}

impl ControlPlane {
    async fn start(&self) -> String {
        let router =
            Router::new()
                .route(
                    "/transfers/{id}/agreement",
                    get(|State(cp): State<Self>| async move {
                        Json(cp.agreement.lock().unwrap().clone())
                    }),
                )
                .route(
                    "/transfers/{id}/dataflow/{notice}",
                    post(
                        |State(cp): State<Self>, Path(heard): Path<(String, String)>| async move {
                            cp.notices.lock().unwrap().push(heard);
                        },
                    ),
                )
                .with_state(self.clone());
        serve(router).await
    }
}

/// `start` answers an address that serves two uses; the third is refused, the control plane
/// hears `completed`, and the flow says so.
#[tokio::test]
#[ignore = "needs DATABASE_URL and REDIS_URL"]
async fn another_control_plane_transfers_with_our_data_plane() {
    let backend = serve(Router::new().route(
        "/weather",
        get(|| async { Json(json!({ "temperature": 22.5 })) }),
    ))
    .await;
    let control_plane = ControlPlane::default();
    let callback = control_plane.start().await;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let us = format!("http://{}", listener.local_addr().unwrap());
    let tenant = format!("dataflows-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let provider = Participant::start_with_options(
        PROVIDER_DID,
        &tenant,
        listener,
        StubAuth::ports(
            &tenant,
            (PROVIDER_DID, &us),
            (CONSUMER_DID, &callback),
            "out",
            "in",
        ),
        ParticipantOptions {
            serve_dataflows: true,
            ..Default::default()
        },
    )
    .await;

    let offer = publish_offer(&provider).await;
    provider
        .post(
            "/api/v1/connector/templates",
            json!({
                "@context": EUNOMIA_CONNECTOR_CONTEXT_URL,
                "@type": "ConnectorTemplate",
                "name": "weather-dataflow",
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
                    {"paramType": "STRING", "name": "ACCESS_URL", "title": "URL", "required": true}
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
                "templateName": "weather-dataflow",
                "templateVersion": "1.0",
                "distributionId": offer.distribution_id,
                "parameters": {"ACCESS_URL": format!("{backend}/weather")}
            }),
        )
        .await;

    let agreement_id = format!("urn:uuid:{}", Uuid::new_v4());
    *control_plane.agreement.lock().unwrap() = json!({
        "@context": ODRL_CONTEXT_URL,
        "@type": "Agreement",
        "@id": agreement_id,
        "target": offer.dataset_id,
        "assigner": PROVIDER_DID,
        "assignee": CONSUMER_DID,
        "permission": [{
            "action": "use",
            "constraint": [{"leftOperand": "count", "operator": "lteq", "rightOperand": 2}]
        }]
    });
    let flow = format!("flow-{}", Uuid::new_v4());
    let started = provider
        .post(
            "/dataflows/start",
            json!({
                "messageId": "m1",
                "dataFlowId": flow,
                "processId": "tp-1",
                "agreementId": agreement_id,
                "counterPartyId": CONSUMER_DID,
                "profile": "https://w3id.org/dspace-sig/profile/http-pull",
                "callbackAddress": callback
            }),
        )
        .await;
    assert_eq!(started["state"], "STARTED", "{started}");
    let address = &started["dataAddress"];
    let url = address["endpoint"].as_str().unwrap();
    let token = address["endpointProperties"]
        .as_array()
        .and_then(|ps| ps.iter().find(|p| p["name"] == "authorization"))
        .and_then(|p| p["value"].as_str());

    assert_eq!(proxy_get(url, None).await.0, 401, "the token is required");
    for n in 1..=2 {
        let (status, body) = proxy_get(url, token).await;
        assert_eq!(status, 200, "pull {n}: {body}");
    }
    assert_eq!(proxy_get(url, token).await.0, 410);

    let told = ("tp-1".to_string(), "completed".to_string());
    for _ in 0..50 {
        if control_plane.notices.lock().unwrap().contains(&told) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(*control_plane.notices.lock().unwrap(), [told]);
    let status = provider.get(&format!("/dataflows/{flow}/status")).await;
    assert_eq!(status["state"], "COMPLETED", "{status}");
}
