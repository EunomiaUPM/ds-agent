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

//! The DPS adapter against an in-process fake data plane that records each call it gets.

use std::str::FromStr;
use std::sync::{Arc, Mutex};

use axum::extract::{Path, State};
use axum::routing::post;
use axum::{Json, Router};
use common::extensions::{DataPlaneConfig, DataPlaneModality, ExtensionContext, Modality};
use common::test_utils::scopes::TestUsers;
use dataplane_api::entities::{
    TransferContextConnectorRole, TransferDirection, TransferProfile, TransferRole,
};
use dataplane_api::hooks::{DataPlaneFacadeTrait, DataplaneHookContext};
use dataplane_remote::configured::ConfiguredDataPlanes;
use dataplane_remote::dps::DpsDataPlane;
use serde_json::{json, Value};
use urn::Urn;

type Calls = Arc<Mutex<Vec<(String, Value)>>>;

/// Serves `/dataflows/*`, answering `prepare` and `start` with an address.
async fn fake_dps() -> (String, Calls) {
    let calls: Calls = Arc::default();
    let app = Router::new()
        .route("/dataflows/{verb}", post(opened))
        .route("/dataflows/{id}/{verb}", post(moved))
        .with_state(calls.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, calls)
}

async fn opened(
    State(calls): State<Calls>,
    Path(verb): Path<String>,
    Json(body): Json<Value>,
) -> Json<Value> {
    calls.lock().unwrap().push((verb.clone(), body));
    Json(json!({
        "dataplaneId": "fake",
        "state": if verb == "start" { "STARTED" } else { "PREPARED" },
        "dataAddress": { "endpointType": "https://w3id.org/idsa/v4.1/HTTP", "endpoint": format!("http://data/{verb}") },
    }))
}

async fn moved(
    State(calls): State<Calls>,
    Path((_, verb)): Path<(String, String)>,
    Json(body): Json<Value>,
) {
    calls.lock().unwrap().push((verb, body));
}

fn config(endpoint: &str, profiles: &[&str]) -> DataPlaneConfig {
    DataPlaneConfig {
        id: "edc-http".into(),
        modality: DataPlaneModality::Dps,
        endpoint: endpoint.into(),
        profiles: profiles.iter().map(|p| p.to_string()).collect(),
        labels: vec!["edc".into()],
        enforces_data_access: false,
        callback: Some("http://us/dsp/current/transfers".into()),
    }
}

fn ctx(role: TransferRole, is_restart: bool) -> DataplaneHookContext {
    DataplaneHookContext {
        process_id: Urn::from_str("urn:uuid:00000000-0000-4000-8000-000000000001").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role,
        transfer_direction: TransferDirection::Pull,
        connector_instance: TransferContextConnectorRole::ConsumerNotHavingConnector,
        data_address: None,
        resolved_data_address: None,
        is_restart,
        profile: Some(TransferProfile::HTTP_PULL),
        agreement_id: Some("urn:agreement:1".into()),
        counter_party_id: Some("did:web:peer".into()),
        reason: None,
    }
}

/// The consumer prepares before its request; the provider starts and hands on the pull address.
#[tokio::test]
async fn consumer_prepares_and_provider_starts() {
    let (url, calls) = fake_dps().await;
    let plane = DpsDataPlane::new(&config(&url, &["http-pull"]));

    let prepared = plane
        .on_transfer_request_pre(&ctx(TransferRole::Consumer, false))
        .await
        .unwrap();
    assert_eq!(
        prepared.unwrap().endpoint.as_deref(),
        Some("http://data/prepare")
    );
    let started = plane
        .on_transfer_start_pre(&ctx(TransferRole::Provider, false))
        .await
        .unwrap();
    assert_eq!(
        started.unwrap().endpoint.as_deref(),
        Some("http://data/start")
    );

    let calls = calls.lock().unwrap();
    let (verb, body) = &calls[1];
    assert_eq!(verb, "start");
    assert_eq!(
        body["dataFlowId"],
        "urn:uuid:00000000-0000-4000-8000-000000000001"
    );
    assert_eq!(body["agreementId"], "urn:agreement:1");
    assert_eq!(
        body["profile"],
        "https://w3id.org/dspace-sig/profile/http-pull"
    );
    assert_eq!(body["callbackAddress"], "http://us/dsp/current/transfers");
}

/// A restart resumes the flow; suspension and termination go out before the state changes.
#[tokio::test]
async fn transitions_reach_the_flow() {
    let (url, calls) = fake_dps().await;
    let plane = DpsDataPlane::new(&config(&url, &["http-pull"]));
    let provider = ctx(TransferRole::Provider, false);

    plane.on_transfer_suspension_pre(&provider).await.unwrap();
    plane
        .on_transfer_start_pre(&ctx(TransferRole::Provider, true))
        .await
        .unwrap();
    plane.on_transfer_termination_pre(&provider).await.unwrap();
    plane.on_transfer_termination_post(&provider).await.unwrap();

    let verbs: Vec<String> = calls.lock().unwrap().iter().map(|c| c.0.clone()).collect();
    assert_eq!(verbs, ["suspend", "resume", "terminate"]);
}

/// A data plane that does not answer fails the hook.
#[tokio::test]
async fn an_unreachable_plane_fails_the_hook() {
    let plane = DpsDataPlane::new(&config("http://127.0.0.1:9", &["http-pull"]));
    assert!(plane
        .on_transfer_request_pre(&ctx(TransferRole::Consumer, false))
        .await
        .is_err());
}

/// Configured DPS planes become DPS declarations; an unknown profile stops their build.
#[test]
fn configured_planes_are_declared() {
    let decls = ConfiguredDataPlanes::decls(&[
        config(
            "http://dps",
            &["https://w3id.org/dspace-sig/profile/http-push"],
        ),
        config("http://dps", &["s3-pull"]),
    ]);
    assert_eq!(decls[0].meta().modality, Modality::Dps);
    let spec = decls[0].build(&ExtensionContext::bare()).unwrap();
    assert_eq!(spec.profiles, [TransferProfile::HTTP_PUSH]);
    assert!(decls[1].build(&ExtensionContext::bare()).is_err());
}
