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

//! FederationService against a federated catalog served on loopback, with the user's peer token
//! mocked.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use catalog_agent::services::federation::service::FederationService;
use catalog_agent::services::federation::views::CrawlState;
use catalog_agent::services::federation::FederationServiceTrait;
use common_access::facades::auth::grants::MockGrantsFacadeTrait;
use common_test_utils::scopes::TestUsers;
use serde_json::{json, Value};
use ymir_core::errors::Errors;
use ymir_gnap::grant_request::access::{AccessNeed, AccessType, ResourceAccess};

use crate::support::context::TestContext;

const DID: &str = "did:jwk:catalog";
const TOKEN: &str = "read-token";

/// A federated catalog on loopback that counts the reads it serves.
struct Catalog {
    base: String,
    reads: Arc<AtomicUsize>,
}

impl Catalog {
    async fn serve(did: &'static str, refuse: bool) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let reads = Arc::new(AtomicUsize::new(0));
        let document = Self::document(did, &base);
        let counter = reads.clone();
        let app = Router::new()
            .route(
                "/.well-known/did.json",
                get(move || async move { Json(document) }),
            )
            .route(
                "/api/v1/federated-catalog",
                get(move |headers: HeaderMap| async move {
                    counter.fetch_add(1, Ordering::SeqCst);
                    let bearer = headers.get("authorization").and_then(|v| v.to_str().ok());
                    if refuse || bearer != Some(&format!("Bearer {TOKEN}")) {
                        return StatusCode::UNAUTHORIZED.into_response();
                    }
                    Json(Self::listing()).into_response()
                }),
            );
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { base, reads }
    }

    fn document(did: &str, base: &str) -> Value {
        json!({
            "id": did,
            "service": [
                {"type": "AuthorizationServer", "serviceEndpoint": format!("{base}/api/v1/gate")},
                {"type": "FederatedCatalog", "serviceEndpoint": format!("{base}/api/v1/federated-catalog")},
                {"type": "ParticipantRegistry", "serviceEndpoint": format!("{base}/api/v1/participants")}
            ]
        })
    }

    fn listing() -> Value {
        json!({
            "catalog": {"id": DID, "name": "Federation"},
            "participants": [
                {
                    "participant_id": "did:web:provider.example",
                    "name": "Provider",
                    "dsp_url": "https://provider.example/dsp/current",
                    "enrolled_at": "2026-12-22T10:00:00Z",
                    "crawl": {"state": "ok", "crawled_at": "2026-12-22T10:01:00Z"},
                    "catalog": {"@type": "Catalog"}
                },
                {
                    "participant_id": "did:jwk:other",
                    "crawl": {"state": "no_access", "error": "refused"}
                }
            ]
        })
    }

    fn read_url(&self) -> String {
        format!("{}/api/v1/federated-catalog", self.base)
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }
}

fn service(url: &str, did: Option<&str>, grants: MockGrantsFacadeTrait) -> FederationService {
    let ctx = TestContext::new()
        .section(json!({"federation": {"url": format!("{url}/"), "did": did}}))
        .grants(grants)
        .build();
    FederationService::new(ctx)
}

/// The user holds a read token towards the catalog's DID for its read URL.
fn holding(read_url: String, token: Option<&'static str>) -> MockGrantsFacadeTrait {
    let mut grants = MockGrantsFacadeTrait::new();
    grants
        .expect_held_peer_token()
        .withf(move |_, peer, need| {
            peer == DID && matches!(need, AccessNeed::Catalog { base } if *base == read_url)
        })
        .times(1)
        .returning(move |_, _, _| Ok(token.map(str::to_string)));
    grants
}

/// Without a `federation` section there is nothing to describe.
#[tokio::test]
async fn without_a_federation_nothing_is_described() {
    let ctx = TestContext::new().build();

    let error = FederationService::new(ctx).describe().await.unwrap_err();

    assert!(matches!(error, Errors::MissingResourceError { .. }));
}

/// The DID document gives the gate, the read and registry URLs and the accesses to ask for.
#[tokio::test]
async fn the_catalog_is_described_from_its_did_document() {
    let catalog = Catalog::serve(DID, false).await;

    let view = service(&catalog.base, Some(DID), MockGrantsFacadeTrait::new())
        .describe()
        .await
        .unwrap();

    assert_eq!(view.url, catalog.base);
    assert_eq!(view.did, DID);
    assert_eq!(view.name, DID);
    assert_eq!(
        view.access_url,
        format!("{}/api/v1/gate/access", catalog.base)
    );
    assert_eq!(view.read_url, catalog.read_url());
    let registry = format!("{}/api/v1/participants", catalog.base);
    assert_eq!(view.registry_url, registry);
    assert_eq!(
        view.read_access,
        vec![ResourceAccess::catalog(catalog.read_url())]
    );
    let enrollment = &view.enrollment_access[0];
    assert_eq!(
        enrollment.r#type,
        AccessType::Other("https://w3id.org/gnap4ds/enrollment".to_string())
    );
    assert_eq!(enrollment.locations, Some(vec![registry]));
}

/// A catalog presenting another DID than the configured one is not trusted.
#[tokio::test]
async fn a_catalog_with_another_did_is_refused() {
    let catalog = Catalog::serve("did:jwk:impostor", false).await;

    let error = service(&catalog.base, Some(DID), MockGrantsFacadeTrait::new())
        .describe()
        .await
        .unwrap_err();

    assert!(matches!(error, Errors::FormatError { .. }));
}

/// The user's read token goes to the catalog, and its listing comes back typed.
#[tokio::test]
async fn the_catalog_is_read_with_the_users_token() {
    let catalog = Catalog::serve(DID, false).await;
    let grants = holding(catalog.read_url(), Some(TOKEN));

    let view = service(&catalog.base, None, grants)
        .read(&TestUsers::alone("ana"))
        .await
        .unwrap();

    assert_eq!(view.catalog.name.as_deref(), Some("Federation"));
    assert_eq!(view.participants.len(), 2);
    assert_eq!(view.participants[0].crawl.state, CrawlState::Ok);
    assert_eq!(
        view.participants[0].catalog,
        Some(json!({"@type": "Catalog"}))
    );
    assert_eq!(view.participants[1].crawl.state, CrawlState::NoAccess);
    assert_eq!(view.participants[1].catalog, None);
    assert_eq!(catalog.reads(), 1);
}

/// Without read access the catalog is not called.
#[tokio::test]
async fn without_read_access_the_catalog_is_not_called() {
    let catalog = Catalog::serve(DID, false).await;
    let grants = holding(catalog.read_url(), None);

    let error = service(&catalog.base, None, grants)
        .read(&TestUsers::alone("ana"))
        .await
        .unwrap_err();

    assert!(matches!(error, Errors::ForbiddenError { .. }));
    assert_eq!(catalog.reads(), 0);
}

/// A token the catalog no longer takes reads as no access, not as a gateway failure.
#[tokio::test]
async fn a_refused_token_reads_as_no_access() {
    let catalog = Catalog::serve(DID, true).await;
    let grants = holding(catalog.read_url(), Some(TOKEN));

    let error = service(&catalog.base, None, grants)
        .read(&TestUsers::alone("ana"))
        .await
        .unwrap_err();

    assert!(matches!(error, Errors::ForbiddenError { .. }));
    assert_eq!(catalog.reads(), 1);
}
