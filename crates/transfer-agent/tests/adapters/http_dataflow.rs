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

//! DPS callback routes: a transfer's agreement, and how each notice reaches the signal channel
//! as its `DataplaneSignal`.

use std::str::FromStr;

use axum::body::{Body, to_bytes};
use axum::extract::Request;
use chrono::Utc;
use common::dsp_common::odrl::OdrlAgreement;
use common::facades::agreement::{HeldAgreement, MockAgreementFacadeTrait};
use common::test_utils::scopes::TestUsers;
use dataplane::DataplaneSignalSender;
use dataplane_api::entities::DataplaneSignal;
use dataplane_api::entities::TransferRole;
use http::StatusCode;
use serde_json::{Value, json};
use tower::ServiceExt;
use transfer_agent::data::repo::transfer_process::MockTransferProcessRepoTrait;
use transfer_agent::entities::ids::TransferProcessId;
use transfer_agent::entities::protocol::{
    ProtocolId, ProtocolState, StateMetadata, TransferCorrelation,
};
use transfer_agent::entities::transfer_process::TransferProcess;
use transfer_agent::protocols::dsp::http::dataflow::DataflowCallbackRouter;
use urn::Urn;
use ymir_core::errors::Errors;

use crate::support::context::TestContext;

const AGREEMENT: &str = "urn:agreement:1";
const PID: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";

async fn post(notice: &str, body: &str) -> (StatusCode, Option<DataplaneSignal>) {
    let (tx, mut rx) = DataplaneSignalSender::open(4);
    let request = Request::post(format!("/{PID}/dataflow/{notice}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = DataflowCallbackRouter::new(TestContext::new().build(), tx)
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

/// A transfer under an agreement, as stored.
fn transfer() -> TransferProcess {
    let mut correlation = TransferCorrelation::empty();
    correlation.agreement_id = Some(Urn::from_str(AGREEMENT).unwrap());
    TransferProcess::rehydrate(
        TransferProcessId::new(Urn::from_str(PID).unwrap()),
        TestUsers::owner("tenant-1"),
        TransferRole::Provider,
        Utc::now(),
        Utc::now(),
        0,
        ProtocolId::Dsp2025_1,
        ProtocolState("STARTED".into()),
        StateMetadata::empty(),
        correlation,
        json!({}),
        None,
    )
}

/// The data plane reads the agreement of a transfer in ODRL, and nothing once it ended.
#[tokio::test]
async fn the_agreement_is_handed_while_it_holds() {
    for holds in [true, false] {
        let mut processes = MockTransferProcessRepoTrait::new();
        processes
            .expect_get_transfer_process_by_id()
            .returning(|_, _| Ok(Some(transfer())));
        let mut agreements = MockAgreementFacadeTrait::new();
        agreements.expect_get_agreement().returning(move |id| {
            if !holds {
                return Err(Errors::validation("the agreement ended"));
            }
            Ok(HeldAgreement {
                odrl: OdrlAgreement {
                    id: id.clone(),
                    assignee: "did:web:them".into(),
                    ..Default::default()
                },
                signed_at: Some(Utc::now()),
                valid_until: None,
            })
        });
        let ctx = TestContext::new()
            .process_repo(processes)
            .negotiation(agreements)
            .build();
        let (tx, _rx) = DataplaneSignalSender::open(1);
        let response = DataflowCallbackRouter::new(ctx, tx)
            .router()
            .oneshot(
                Request::get(format!("/{PID}/agreement"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status().is_success(), holds);
        if holds {
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            let agreement: Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(agreement["@id"], AGREEMENT);
            assert_eq!(agreement["assignee"], "did:web:them");
            assert!(agreement["timestamp"].is_string(), "{agreement}");
        }
    }
}
