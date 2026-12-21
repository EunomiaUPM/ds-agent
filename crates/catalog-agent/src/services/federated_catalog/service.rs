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

//! Reads the Federated Catalog's cache with `POST {url}/v4/catalogs/request`, page by page.

use axum::http::{HeaderMap, HeaderName, HeaderValue};
use common::config::types::FederatedCatalogConfig;
use serde_json::{json, Value};
use ymir_core::client::ClientExt;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::utils::http_client;

use crate::services::federated_catalog::{FederatedCatalogEntry, FederatedCatalogServiceTrait};

pub struct FederatedCatalogService {
    config: Option<FederatedCatalogConfig>,
}

impl FederatedCatalogService {
    /// Catalogs asked per request.
    pub const PAGE_SIZE: usize = 500;
    /// Pages read at most, so a misbehaving catalog cannot keep the agent looping.
    pub const MAX_PAGES: usize = 20;

    pub fn new(config: Option<FederatedCatalogConfig>) -> Self {
        Self { config }
    }

    fn headers(config: &FederatedCatalogConfig) -> Outcome<HeaderMap> {
        let mut headers = HeaderMap::new();
        let key = HeaderValue::from_str(config.api_key.expose()).map_err(|_| {
            Errors::parse("the federated catalog API key is not a valid header value")
        })?;
        headers.insert(HeaderName::from_static("x-api-key"), key);
        headers.insert(
            axum::http::header::ACCEPT,
            HeaderValue::from_static("application/json"),
        );
        Ok(headers)
    }

    fn query(offset: usize) -> Value {
        json!({
            "@context": { "@vocab": "https://w3id.org/edc/v0.0.1/ns/" },
            "@type": "QuerySpec",
            "offset": offset,
            "limit": Self::PAGE_SIZE,
        })
    }

    async fn fetch_all(config: &FederatedCatalogConfig) -> Outcome<Vec<Value>> {
        let url = config.catalogs_request_url();
        let headers = Self::headers(config)?;
        let mut catalogs = Vec::new();
        for page in 0..Self::MAX_PAGES {
            let batch: Vec<Value> = http_client()
                .post_json(
                    &url,
                    Some(headers.clone()),
                    &Self::query(page * Self::PAGE_SIZE),
                )
                .await?;
            let last = batch.len() < Self::PAGE_SIZE;
            catalogs.extend(batch);
            if last {
                break;
            }
        }
        Ok(catalogs)
    }
}

#[async_trait::async_trait]
impl FederatedCatalogServiceTrait for FederatedCatalogService {
    fn is_configured(&self) -> bool {
        self.config.is_some()
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "federated-catalog"))]
    async fn get_all(&self) -> Outcome<Vec<FederatedCatalogEntry>> {
        let Some(config) = &self.config else {
            return Ok(Vec::new());
        };
        Ok(FederatedCatalogEntry::from_catalogs(
            Self::fetch_all(config).await?,
        ))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "federated-catalog"))]
    async fn get(&self, participant_id: &str) -> Outcome<Option<FederatedCatalogEntry>> {
        Ok(self
            .get_all()
            .await?
            .into_iter()
            .find(|e| e.participant_id == participant_id))
    }
}
