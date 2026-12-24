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

//! The DSP catalog routes behind the peer doors (Access::catalog), through the catalog flow, over
//! a mocked provider service, resources, grants and mates.

use std::sync::Arc;

use auth_api::{MockGrantsFacadeTrait, MockParticipantsFacadeTrait, VerifiedPeer};
use axum::body::Body;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::Router;
use catalog_agent::data::repo::governance::MockGovernanceRepoTrait;
use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::governance::GovernancePolicy;
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::protocols::dsp::http::dsp::DspRouter;
use catalog_agent::protocols::dsp::services::dsp_catalog::MockDspCatalogServiceTrait;
use catalog_agent::protocols::dsp::services::rpc_catalog::MockRpcCatalogServiceTrait;
use catalog_agent::protocols::dsp::setup::context::DspContext;
use controlplane_spi::{DspMessage, Validator};
use serde_json::{json, Value};
use tower::ServiceExt;
use ymir_core::errors::Errors;
use ymir_core::types::access::{RolePath, Visibility};

use crate::support::builders::{catalog, dataset, id, main_catalog};
use crate::support::context::TestContext;

const DATASET: &str = "urn:dataset:9f8c7a2e-0000-0000-0000-000000000001";

/// A router whose peer is always verified, whose catalog is fixed and whose datasets are unknown.
fn router() -> Router {
    let mut resources = MockResourceRepoTrait::new();
    resources.expect_get_by_id().returning(|_, _| Ok(None));
    router_over(resources, None)
}

/// The same router over given resources and, if any, one governance policy.
fn router_over(resources: MockResourceRepoTrait, governance: Option<GovernancePolicy>) -> Router {
    let mut grants = MockGrantsFacadeTrait::new();
    grants.expect_verify_token().returning(|_| {
        Ok(VerifiedPeer {
            participant_id: "did:example:consumer".into(),
            role: RolePath::root(),
            visibility: Visibility::Public,
        })
    });
    let mut mates = MockParticipantsFacadeTrait::new();
    mates
        .expect_get_by_id()
        .returning(|_, id| Err(Errors::missing_resource(id, "not a mate")));
    let mut repo = MockGovernanceRepoTrait::new();
    let all = governance.clone().into_iter().collect::<Vec<_>>();
    repo.expect_all().returning(move || Ok(all.clone()));
    let chain = governance.into_iter().collect::<Vec<_>>();
    repo.expect_of_resources()
        .returning(move |_| Ok(chain.clone()));
    let app = TestContext::new()
        .grants(grants)
        .mates(mates)
        .resource_repo(resources)
        .governance_repo(repo)
        .build();
    let mut catalog = MockDspCatalogServiceTrait::new();
    catalog
        .expect_catalog()
        .returning(|_| Ok(json!({"@type": "Catalog"})));
    let ctx = DspContext::with(
        app,
        Arc::new(catalog),
        Arc::new(MockRpcCatalogServiceTrait::new()),
    )
    .unwrap();
    DspRouter::new(ctx).router()
}

async fn send(method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    send_to(router(), method, path, body).await
}

async fn send_to(
    router: Router,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", "Bearer tok")
        .header("content-type", "application/json")
        .body(
            body.map(|b| Body::from(b.to_string()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

/// A catalog request read through RDF is answered with the catalog.
#[tokio::test]
async fn catalog_request_is_answered() {
    let (status, body) = send(
        "POST",
        "/request",
        Some(json!({"@context": ["https://w3id.org/dspace/2025/1/context.jsonld"], "@type": "CatalogRequestMessage"})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["@type"], "Catalog");
}

/// A body that declares no catalog request is a 400 `CatalogError` (DSP 6.2.3).
#[tokio::test]
async fn body_without_message_type_is_a_catalog_error() {
    let (status, body) = send("POST", "/request", Some(json!({"filter": []}))).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["@type"], "CatalogError");
    assert_eq!(body["code"], "400");
}

/// An unknown dataset is a 404 with a `CatalogError` body.
#[tokio::test]
async fn unknown_dataset_is_a_404_catalog_error() {
    let (status, body) = send("GET", &format!("/datasets/{DATASET}"), None).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["@type"], "CatalogError");
    assert!(body["reason"].as_array().is_some_and(|r| !r.is_empty()));
}

/// A dataset id that is not a URN is a 400 `CatalogError`.
#[tokio::test]
async fn malformed_dataset_id_is_a_400_catalog_error() {
    let (status, body) = send("GET", "/datasets/not-a-urn", None).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["@type"], "CatalogError");
}

/// A dataset whose governance does not let the peer discover it is a bare 404: no reason
/// says a policy exists.
#[tokio::test]
async fn a_governed_dataset_is_hidden_as_a_404() {
    let mut resources = MockResourceRepoTrait::new();
    resources.expect_get_by_id().returning(|_, urn| {
        Ok(Some(if urn.to_string() == id(ResourceKind::Dataset, 3) {
            dataset(3, 1)
        } else {
            catalog(1)
        }))
    });
    resources
        .expect_get_main()
        .returning(|_| Ok(Some(main_catalog(0))));
    let lab_only = GovernancePolicy {
        resource_id: id(ResourceKind::Dataset, 3),
        content: json!({"permission": [{"action": "eunomia:discover", "constraint": [
            {"leftOperand": "eunomia:participant", "operator": "eq", "rightOperand": "did:web:lab"}
        ]}]}),
        version: 1,
        updated_at: chrono::Utc::now(),
    };
    let router = router_over(resources, Some(lab_only));

    let (status, body) = send_to(
        router,
        "GET",
        &format!("/datasets/{}", id(ResourceKind::Dataset, 3)),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!body.to_string().contains("POLICY"));
}

/// A rule as an extension package writes it, on every DSP message of this agent.
struct PackageRules;

#[controlplane_spi::rules]
impl PackageRules {
    /// Refuses a message that carries this term, whatever the peer calls it.
    #[rule("catalog.dsp.*", stage = Profile)]
    fn refused() -> Validator<DspMessage> {
        Validator::new().ensure("message", "refused by the package", |m: &DspMessage| {
            !m.peer.is_empty()
                && !m
                    .expanded
                    .to_string()
                    .contains("https://example.org/refused")
        })
    }
}

/// A package's rule reads what the peer sent and its refusal is answered as any other.
#[tokio::test]
async fn a_package_rule_refuses_a_message() {
    let (status, body) = send(
        "POST",
        "/request",
        Some(json!({
            "@context": ["https://w3id.org/dspace/2025/1/context.jsonld", {"no": "https://example.org/refused"}],
            "@type": "CatalogRequestMessage",
            "no": true
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["@type"], "CatalogError");
    assert!(
        body["reason"]
            .to_string()
            .contains("refused by the package"),
        "{body}"
    );
}
