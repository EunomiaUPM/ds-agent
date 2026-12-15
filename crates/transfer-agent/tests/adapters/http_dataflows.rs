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

//! `/dataflows/*` over a mocked service: which call each path is, and its body.

use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use dataplane_remote::signaling::messages::{
    DataFlowResponse, DataFlowStatus, FlowMove, FlowOpening,
};
use http::StatusCode;
use serde_json::{Value, json};
use tower::ServiceExt;
use transfer_agent::http::dataflows::DataflowRouter;
use transfer_agent::services::dataflows::MockDataflowServiceTrait;

async fn send(
    service: MockDataflowServiceTrait,
    method: &str,
    path: &str,
    body: &str,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = DataflowRouter::new(Arc::new(service))
        .router()
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or_default())
}

/// `start` takes a plain DPS message, without our own fields, and answers the address.
#[tokio::test]
async fn start_takes_a_plain_dps_message() {
    let mut service = MockDataflowServiceTrait::new();
    service
        .expect_open()
        .withf(|opening, message| *opening == FlowOpening::Start && message.role.is_none())
        .returning(|_, _| {
            Ok(DataFlowResponse {
                dataplane_id: None,
                data_address: None,
                state: Some("STARTED".into()),
            })
        });
    let body = json!({"messageId": "m1", "dataFlowId": "flow-1", "processId": "tp-1"});
    let (status, answer) = send(service, "POST", "/start", &body.to_string()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["state"], "STARTED");
}

/// A transition may come without a body; the status is read by id.
#[tokio::test]
async fn transitions_and_status_name_the_flow() {
    let mut service = MockDataflowServiceTrait::new();
    service
        .expect_transition()
        .withf(|id, to, _| id == "flow-1" && *to == FlowMove::Suspend)
        .returning(|_, _, _| Ok(()));
    let (status, _) = send(service, "POST", "/flow-1/suspend", "").await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let mut service = MockDataflowServiceTrait::new();
    service.expect_status().returning(|id| {
        Ok(DataFlowStatus {
            data_flow_id: id.into(),
            state: "SUSPENDED".into(),
        })
    });
    let (_, answer) = send(service, "GET", "/flow-1/status", "").await;
    assert_eq!(
        answer,
        json!({"dataFlowId": "flow-1", "state": "SUSPENDED"})
    );
}

/// A call that is not of the protocol is a 404 and reaches no service.
#[tokio::test]
async fn unknown_calls_are_not_found() {
    let service = MockDataflowServiceTrait::new();
    let (status, _) = send(service, "POST", "/flow-1/explode", "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
