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

//! The Federated Catalog API over a mocked service: whether one is configured and who it crawled,
//! never the catalogs themselves (those are read live, with a grant).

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
        catalog: json!({"@id": "urn:catalog:1", "participantId": did, "dataset": [{"@id": "ds-1"}]}),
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

/// The list names the participants and their DSP endpoints, and nothing of their catalogs.
#[tokio::test]
async fn configured_list_has_the_participants_but_not_their_catalogs() {
    let mut service = MockFederatedCatalogServiceTrait::new();
    service
        .expect_get_all()
        .returning(|| Ok(vec![entry("did:web:a"), entry("did:web:b")]));
    service.expect_is_configured().return_const(true);

    let (status, body) = get(service, "/").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"configured": true, "participants": [
            {"participant_id": "did:web:a", "dsp_url": "http://peer/dsp/current"},
            {"participant_id": "did:web:b", "dsp_url": "http://peer/dsp/current"},
        ]})
    );
}

/// No route hands out one participant's cached catalog.
#[tokio::test]
async fn no_catalog_by_participant() {
    let service = MockFederatedCatalogServiceTrait::new();

    let (status, _) = get(service, &format!("/{}", PathId::encode("did:web:a"))).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}
