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

//! The Federated Catalog API over a mocked service: whether one is configured, its participants
//! and one participant's catalog by base64url DID.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use catalog_agent::http::federated_catalog::FederatedCatalogRouter;
use catalog_agent::services::federated_catalog::{
    FederatedCatalogEntry, MockFederatedCatalogServiceTrait,
};
use common::test_utils::scopes::TestUsers;
use serde_json::{json, Value};
use tower::ServiceExt;
use ymir_http::PathId;

use crate::support::context::TestContext;

fn entry(did: &str) -> FederatedCatalogEntry {
    FederatedCatalogEntry {
        participant_id: did.to_string(),
        dsp_url: Some("http://peer/dsp/current".to_string()),
        catalog: json!({"@id": "urn:catalog:1", "participantId": did}),
    }
}

async fn get(service: MockFederatedCatalogServiceTrait, uri: &str) -> (StatusCode, Value) {
    let mut request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    request.extensions_mut().insert(TestUsers::alone("ana"));
    let ctx = TestContext::new().federated_catalog(service).build();
    let response = FederatedCatalogRouter::new(ctx)
        .router()
        .oneshot(request)
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// Unconfigured, the list is a 200 that says so, for the console to fall back to the authority.
#[tokio::test]
async fn unconfigured_list_says_so() {
    let mut service = MockFederatedCatalogServiceTrait::new();
    service.expect_get_all().returning(|| Ok(vec![]));
    service.expect_is_configured().return_const(false);

    let (status, body) = get(service, "/").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"configured": false, "participants": []}));
}

#[tokio::test]
async fn configured_list_has_the_participants() {
    let mut service = MockFederatedCatalogServiceTrait::new();
    service
        .expect_get_all()
        .returning(|| Ok(vec![entry("did:web:a"), entry("did:web:b")]));
    service.expect_is_configured().return_const(true);

    let (status, body) = get(service, "/").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["configured"], true);
    assert_eq!(body["participants"][1]["participant_id"], "did:web:b");
    assert_eq!(
        body["participants"][0]["dsp_url"],
        "http://peer/dsp/current"
    );
}

#[tokio::test]
async fn participant_by_base64url_did() {
    let mut service = MockFederatedCatalogServiceTrait::new();
    service.expect_is_configured().return_const(true);
    service
        .expect_get()
        .withf(|did| did == "did:web:a")
        .returning(|did| Ok(Some(entry(did))));

    let (status, body) = get(service, &format!("/{}", PathId::encode("did:web:a"))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["catalog"]["@id"], "urn:catalog:1");
}

/// A participant the cache does not hold, and any participant with no Federated Catalog, are 404.
#[tokio::test]
async fn missing_participant_or_catalog_is_not_found() {
    let mut held = MockFederatedCatalogServiceTrait::new();
    held.expect_is_configured().return_const(true);
    held.expect_get().returning(|_| Ok(None));
    let mut none = MockFederatedCatalogServiceTrait::new();
    none.expect_is_configured().return_const(false);

    let uri = format!("/{}", PathId::encode("did:web:a"));
    assert_eq!(get(held, &uri).await.0, StatusCode::NOT_FOUND);
    assert_eq!(get(none, &uri).await.0, StatusCode::NOT_FOUND);
}
