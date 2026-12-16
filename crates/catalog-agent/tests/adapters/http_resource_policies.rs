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

//! The resource policies API over a mocked catalog tree: origins on the wire, and 404 on what
//! carries no policies.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::http::resource_policies::ResourcePoliciesRouter;
use common::test_utils::scopes::TestUsers;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::support::builders::{distribution, id};
use crate::support::tree::{only, Tree};

async fn get(resource: &str) -> (StatusCode, Value) {
    let ctx = Tree::new()
        .with(distribution(4, 3, 2, "http+pull"))
        .offer(1, ResourceKind::Catalog, 5, &[])
        .clauses(1, json!({"constraint": [only("did:web:lab")]}))
        .context()
        .build();
    let mut request = Request::get(format!("/{resource}"))
        .body(Body::empty())
        .unwrap();
    request.extensions_mut().insert(TestUsers::alone("ana"));
    let response = ResourcePoliciesRouter::new(ctx)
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

/// Each policy of a dataset travels with its origin, and the published offers with their source.
#[tokio::test]
async fn dataset_policies_carry_their_origin() {
    let (status, found) = get(&id(ResourceKind::Dataset, 6)).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["offers"][0]["origin"]["inherited"], true);
    assert_eq!(
        found["offers"][0]["origin"]["id"],
        json!(id(ResourceKind::Catalog, 5))
    );
    assert_eq!(
        found["effective"][0]["inheritedFrom"],
        json!(id(ResourceKind::Catalog, 5))
    );
    assert_eq!(
        found["effective"][0]["clausesFrom"],
        json!([id(ResourceKind::Catalog, 1)])
    );
}

/// A catalog publishes no offer itself; a distribution carries no policies at all.
#[tokio::test]
async fn only_datasets_publish_offers() {
    let (status, catalog) = get(&id(ResourceKind::Catalog, 5)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(catalog.get("effective").is_none(), "{catalog}");
    assert_eq!(catalog["offers"][0]["origin"]["inherited"], false);

    let (status, _) = get(&id(ResourceKind::Distribution, 4)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
