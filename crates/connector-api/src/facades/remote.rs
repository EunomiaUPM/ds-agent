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

use axum::http::StatusCode;
use common_access::facades::service_headers;
use urn::Urn;
use ymir_client::{http_client, ClientExt};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostSetConfigTrait, Transport};
use ymir_core::errors::{Errors, Outcome, PetitionFailure};
use ymir_core::types::JsonLd;
use ymir_vault::VaultTrait;

use crate::entities::connector_instance::ConnectorInstanceDto;
use crate::facades::transfer_guard::{ActiveTransferGuard, ActiveTransfers};
use crate::facades::ConnectorInstanceFacadeTrait;

/// Instances read from the catalog agent's connector API.
///
/// The calls carry no user token yet: the catalog agent answers for whoever its identity
/// provider gives. Propagating the caller is pending (as for the auth facades).
pub struct ConnectorInstanceRemoteFacade {
    instances_url: String,
    /// Holds the deployment's service token, read at each call.
    vault: Arc<dyn VaultTrait>,
}

impl ConnectorInstanceRemoteFacade {
    /// `catalog` locates the agent hosting the connector.
    pub fn new(catalog: &ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self {
            instances_url: format!(
                "{}{}/connector/instances",
                catalog.hosts().url(Transport::Http),
                catalog.api_path()
            ),
            vault,
        }
    }

    /// A 404 is an absent instance, as the local service reports it.
    async fn fetch(&self, url: &str) -> Outcome<Option<ConnectorInstanceDto>> {
        match http_client()
            .get_json::<JsonLd<ConnectorInstanceDto>>(url, service_headers(&*self.vault).await)
            .await
        {
            Ok(instance) => Ok(Some(instance.into_inner())),
            Err(Errors::PetitionError {
                failure: PetitionFailure::HttpStatus(StatusCode::NOT_FOUND),
                ..
            }) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

#[async_trait::async_trait]
impl ConnectorInstanceFacadeTrait for ConnectorInstanceRemoteFacade {
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(peer.service = "connector")
    )]
    async fn get_instance_by_id(&self, id: &Urn) -> Outcome<Option<ConnectorInstanceDto>> {
        self.fetch(&format!("{}/{id}", self.instances_url)).await
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(peer.service = "connector")
    )]
    async fn get_instance_by_distribution(
        &self,
        distribution_id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>> {
        let url = format!("{}/distribution/{distribution_id}", self.instances_url);
        self.fetch(&url).await
    }
}

/// The transfers using an instance, counted by the transfer agent. When it does not answer, the
/// error stops the deletion.
pub struct ActiveTransferRemoteGuard {
    instances_url: String,
    /// Holds the deployment's service token, read at each call.
    vault: Arc<dyn VaultTrait>,
}

impl ActiveTransferRemoteGuard {
    /// `transfer` locates the agent hosting the dataplane.
    pub fn new(transfer: &ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self {
            instances_url: format!(
                "{}{}/transfer-agent/dataplane/connector-instances",
                transfer.hosts().url(Transport::Http),
                transfer.api_path()
            ),
            vault,
        }
    }
}

#[async_trait::async_trait]
impl ActiveTransferGuard for ActiveTransferRemoteGuard {
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(peer.service = "dataplane")
    )]
    async fn count_active_transfers(&self, instance_id: &Urn) -> Outcome<u64> {
        let url = format!("{}/{instance_id}/active-transfers", self.instances_url);
        let headers = service_headers(&*self.vault).await;
        let count: ActiveTransfers = http_client().get_json(&url, headers).await?;
        Ok(count.active)
    }
}
