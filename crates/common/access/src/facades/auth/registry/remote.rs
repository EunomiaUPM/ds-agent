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

//! Adapter that registers datasets with the auth agent over HTTP.

use std::sync::Arc;

use async_trait::async_trait;
use common_dsp::routes::auth::gate;
use serde_json::Value;
use ymir_client::{http_client, ClientExt, HttpBody};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostSetConfigTrait, Transport};
use ymir_core::errors::Outcome;
use ymir_vault::VaultTrait;

use super::RegistryFacadeTrait;
use crate::facades::service_headers::service_headers;
use crate::registered_dataset;

/// Registration through the auth agent's API; like the other auth facades, without a user token.
pub struct RegistryRemoteFacade {
    config: ApiAddress,
    /// Where the deployment's service token is read, at each call.
    vault: Arc<dyn VaultTrait>,
}

impl RegistryRemoteFacade {
    pub fn new(config: ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self { config, vault }
    }

    fn url(&self, suffix: &str) -> String {
        format!(
            "{}{}{}{}",
            self.config.hosts().url(Transport::Http),
            self.config.api_path(),
            gate::PREFIX,
            suffix
        )
    }
}

#[async_trait]
impl RegistryFacadeTrait for RegistryRemoteFacade {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn sync_datasets(&self, datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        let url = self.url(gate::REGISTRY_DATASETS);
        http_client()
            .put_json::<_, Value>(&url, service_headers(&*self.vault).await, &datasets)
            .await
            .map(|_| ())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth", count = datasets.len()))]
    async fn upsert_datasets(&self, datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        if datasets.is_empty() {
            return Ok(());
        }
        let url = self.url(gate::REGISTRY_DATASETS);
        http_client()
            .post_ok(
                &url,
                service_headers(&*self.vault).await,
                HttpBody::json(&datasets)?,
            )
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth", count = ids.len()))]
    async fn unregister_datasets(&self, ids: Vec<String>) -> Outcome<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let url = self.url(gate::REGISTRY_DATASETS_REMOVE);
        http_client()
            .post_ok(
                &url,
                service_headers(&*self.vault).await,
                HttpBody::json(&ids)?,
            )
            .await
    }
}
