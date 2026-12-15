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

//! DPS callback routes: each notice reaches the signal channel as its `DataplaneSignal`.

use std::str::FromStr;

use axum::body::Body;
use axum::extract::Request;
use dataplane::{DataplaneSignal, DataplaneSignalSender};
use http::StatusCode;
use tower::ServiceExt;
use transfer_agent::protocols::dsp::http::dataflow::DataflowCallbackRouter;
use urn::Urn;

const PID: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";

async fn post(notice: &str, body: &str) -> (StatusCode, Option<DataplaneSignal>) {
    let (tx, mut rx) = DataplaneSignalSender::open(4);
    let request = Request::post(format!("/{PID}/dataflow/{notice}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = DataflowCallbackRouter::new(tx)
        .router()
        .oneshot(request)
        .await
        .unwrap();
    (response.status(), rx.try_recv().ok())
}

/// `started` carries the address the data plane hands on.
#[tokio::test]
async fn started_becomes_a_started_signal() {
    let body = r#"{"dataAddress":{"endpointType":"HTTP","endpoint":"http://data"}}"#;
    let (status, signal) = post("started", body).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let Some(DataplaneSignal::Started {
        transfer_process_id,
        address,
    }) = signal
    else {
        panic!("expected Started, got {signal:?}");
    };
    assert_eq!(transfer_process_id, Urn::from_str(PID).unwrap());
    assert_eq!(address.unwrap().endpoint.as_deref(), Some("http://data"));
}

/// `errored` fails the transfer with the reason given; `completed` needs no body.
#[tokio::test]
async fn errored_and_completed_become_signals() {
    let (_, signal) = post("errored", r#"{"reason":"disk full"}"#).await;
    assert!(
        matches!(signal, Some(DataplaneSignal::Failed { reason, .. }) if reason == "disk full")
    );
    let (_, signal) = post("completed", "").await;
    assert!(matches!(signal, Some(DataplaneSignal::Completed { .. })));
}

/// An unknown notice is a 404 and sends nothing.
#[tokio::test]
async fn unknown_notice_sends_nothing() {
    let (status, signal) = post("exploded", "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(signal.is_none());
}
