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

//! The clauses API over a mocked catalog tree: what a catalog adds, and what it may not add.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::http::clauses::ClauseRouter;
use common::test_utils::scopes::TestUsers;
use serde_json::{json, Value};
use tower::ServiceExt;

use crate::support::builders::{id, offer, urn};
use crate::support::tree::{only, Tree};

async fn call(tree: Tree, method: &str, catalog: u32, body: Option<Value>) -> (StatusCode, Value) {
    let mut request = Request::builder()
        .method(method)
        .uri(format!("/{}", id(ResourceKind::Catalog, catalog)))
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    request.extensions_mut().insert(TestUsers::alone("ana"));
    let router = ClauseRouter::new(tree.context().build()).router();
    let response = router.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// A catalog's clauses are read by its id; one without them is a 404.
#[tokio::test]
async fn clauses_are_read_by_catalog() {
    let content = json!({"constraint": [only("did:web:lab")]});
    let tree = || Tree::new().clauses(5, content.clone());

    let (status, found) = call(tree(), "GET", 5, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["catalogId"], json!(id(ResourceKind::Catalog, 5)));
    assert_eq!(found["content"], content);

    assert_eq!(call(tree(), "GET", 1, None).await.0, StatusCode::NOT_FOUND);
}

/// Clauses that break an offer are a 400 whose reasons name the offer.
#[tokio::test]
async fn refusal_names_the_broken_offer() {
    let tree = Tree::new().offer(1, ResourceKind::Dataset, 6, &[only("did:web:other")]);
    let content = json!({"constraint": [only("did:web:lab")]});

    let (status, refused) = call(tree, "PUT", 5, Some(content)).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    let broken = offer(1, &urn(ResourceKind::Dataset, 6)).id.to_string();
    assert!(refused.to_string().contains(&broken), "{refused}");
}
