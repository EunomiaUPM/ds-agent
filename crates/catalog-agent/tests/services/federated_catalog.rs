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

//! The Federated Catalog's cache read through its Management API: one entry per participant,
//! the API key on every request, page after page.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use catalog_agent::services::federated_catalog::service::FederatedCatalogService;
use catalog_agent::services::federated_catalog::{
    FederatedCatalogEntry, FederatedCatalogServiceTrait,
};
use common::config::types::FederatedCatalogConfig;
use serde_json::{json, Value};

const KEY: &str = "fc-key";

fn catalog(i: usize) -> Value {
    json!({
        "@id": format!("urn:catalog:{i}"),
        "@type": "Catalog",
        "participantId": format!("did:web:p{i}"),
        "edc:originator": format!("http://p{i}/dsp/current"),
    })
}

/// A Federated Catalog holding `total` catalogs; it counts the requests it answers.
#[derive(Clone)]
struct FakeFc {
    total: usize,
    requests: Arc<AtomicUsize>,
}

impl FakeFc {
    async fn request(
        State(fc): State<Self>,
        headers: HeaderMap,
        Json(query): Json<Value>,
    ) -> Response {
        fc.requests.fetch_add(1, Ordering::SeqCst);
        if headers.get("x-api-key").and_then(|v| v.to_str().ok()) != Some(KEY) {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        let offset = query["offset"].as_u64().unwrap() as usize;
        let limit = query["limit"].as_u64().unwrap() as usize;
        let page: Vec<Value> = (offset..fc.total.min(offset + limit))
            .map(catalog)
            .collect();
        Json(page).into_response()
    }

    /// Serves it on a free port; the config points at its Management API.
    async fn serve(total: usize, key: &str) -> (FederatedCatalogConfig, Arc<AtomicUsize>) {
        let requests = Arc::new(AtomicUsize::new(0));
        let fc = Self {
            total,
            requests: requests.clone(),
        };
        let app = Router::new()
            .route("/api/management/v4/catalogs/request", post(Self::request))
            .with_state(fc);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let config = serde_json::from_value(json!({
            "url": format!("http://{addr}/api/management/"),
            "api_key": key,
        }))
        .unwrap();
        (config, requests)
    }
}

/// The participant comes from `participantId` (plain, `@id` or `@value`) and the DSP endpoint
/// from `edc:originator`; a catalog naming no participant is left out, a repeated one keeps the
/// first.
#[test]
fn entries_are_one_per_participant() {
    let entries = FederatedCatalogEntry::from_catalogs(vec![
        catalog(1),
        json!({"@id": "urn:catalog:x", "dspace:participantId": {"@id": "did:web:p2"}}),
        json!({"@id": "urn:catalog:anonymous"}),
        json!({"@id": "urn:catalog:again", "participantId": [{"@value": "did:web:p1"}]}),
    ]);

    let ids: Vec<_> = entries.iter().map(|e| e.participant_id.as_str()).collect();
    assert_eq!(ids, ["did:web:p1", "did:web:p2"]);
    assert_eq!(entries[0].dsp_url.as_deref(), Some("http://p1/dsp/current"));
    assert_eq!(entries[0].catalog["@id"], "urn:catalog:1");
    assert_eq!(entries[1].dsp_url, None);
}

/// Without a Federated Catalog in the config there is nothing to read, and no request.
#[tokio::test]
async fn unconfigured_reads_nothing() {
    let service = FederatedCatalogService::new(None);

    assert!(!service.is_configured());
    assert!(service.get_all().await.unwrap().is_empty());
    assert_eq!(service.get("did:web:p1").await.unwrap(), None);
}

/// More catalogs than a page: the service asks again from the next offset until a short page.
#[tokio::test]
async fn reads_every_page_with_the_key() {
    let total = FederatedCatalogService::PAGE_SIZE + 3;
    let (config, requests) = FakeFc::serve(total, KEY).await;
    let service = FederatedCatalogService::new(Some(config));

    let entries = service.get_all().await.unwrap();

    assert_eq!(entries.len(), total);
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    let found = service
        .get(&format!("did:web:p{}", total - 1))
        .await
        .unwrap();
    assert_eq!(
        found.unwrap().catalog["@id"],
        format!("urn:catalog:{}", total - 1)
    );
    assert_eq!(service.get("did:web:nobody").await.unwrap(), None);
}

/// A key the Federated Catalog refuses is the agent's upstream failure, not an empty list.
#[tokio::test]
async fn refused_key_is_an_upstream_error() {
    let (config, _) = FakeFc::serve(1, "wrong-key").await;
    let service = FederatedCatalogService::new(Some(config));

    let error = service.get_all().await.unwrap_err();

    assert_eq!(error.into_response().status(), StatusCode::BAD_GATEWAY);
}
