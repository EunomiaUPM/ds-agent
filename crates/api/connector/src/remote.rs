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

//! HTTP adapter for agents in another process.

use std::sync::Arc;

use common_access::AgentClient;
use common_dsp::routes::connector::instances;
use urn::Urn;
use ymir_core::config::address::ApiAddress;
use ymir_core::errors::Outcome;
use ymir_core::types::JsonLd;
use ymir_http::routes::fill;
use ymir_vault::VaultTrait;

use crate::{ConnectorInstanceDto, ConnectorInstanceFacadeTrait};

/// Instances read from the catalog agent's connector API.
///
/// The calls carry no user token yet: the catalog agent answers for whoever its identity
/// provider gives. Propagating the caller is pending (as for the auth facades).
pub struct ConnectorInstanceRemoteFacade {
    client: AgentClient,
}

impl ConnectorInstanceRemoteFacade {
    /// Path segment the catalog agent mounts the connector under.
    const SERVICE: &'static str = "/connector";

    /// `catalog` locates the agent hosting the connector.
    pub fn new(catalog: &ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        let prefix = format!("{}{}", Self::SERVICE, instances::PREFIX);
        Self {
            client: AgentClient::new(catalog, &prefix, vault),
        }
    }

    fn of_use(instance: &Urn, transfer: &Urn) -> String {
        fill(&fill(instances::USE, instance.as_str()), transfer.as_str())
    }

    async fn find(&self, route: &str, id: &Urn) -> Outcome<Option<ConnectorInstanceDto>> {
        let found: Option<JsonLd<_>> = self.client.find(&fill(route, id.as_str())).await?;
        Ok(found.map(JsonLd::into_inner))
    }
}

#[async_trait::async_trait]
impl ConnectorInstanceFacadeTrait for ConnectorInstanceRemoteFacade {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "connector"))]
    async fn get_instance_by_id(&self, id: &Urn) -> Outcome<Option<ConnectorInstanceDto>> {
        self.find(instances::BY_ID, id).await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "connector"))]
    async fn get_instance_by_distribution(
        &self,
        distribution_id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>> {
        self.find(instances::BY_DISTRIBUTION, distribution_id).await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "connector"))]
    async fn start_use(&self, instance: &Urn, transfer: &Urn) -> Outcome<()> {
        let path = Self::of_use(instance, transfer);
        self.client.put(&path, &()).await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "connector"))]
    async fn end_use(&self, instance: &Urn, transfer: &Urn) -> Outcome<()> {
        self.client.delete(&Self::of_use(instance, transfer)).await
    }
}
