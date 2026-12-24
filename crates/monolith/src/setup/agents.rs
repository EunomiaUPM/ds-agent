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

//! The agents that work over auth, each with the facades of the ones before it.

use std::sync::Arc;

use catalog_agent::setup::{CatalogAgentModule, CatalogPorts};
use common_access::facades::agreement::notices::AgreementNotices;
use common_access::facades::auth::AuthPorts;
use connector::LateBoundTransferGuard;
use transfer_agent::setup::AgentExtensions;
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;

use super::shared::Shared;
use crate::DsAgentConfig;

/// What all of them are composed with.
pub(super) struct Agents<'a> {
    pub config: &'a DsAgentConfig,
    pub root: &'a RootContext,
    pub shared: &'a Shared,
    pub auth: &'a AuthPorts,
    pub extensions: &'a AgentExtensions,
}

impl Agents<'_> {
    /// `guard` keeps the connectors in use from being deleted; transfer binds it later.
    pub async fn catalog(
        &self,
        guard: &Arc<LateBoundTransferGuard>,
    ) -> Outcome<CatalogAgentModule> {
        let ports = CatalogPorts::local(self.auth.clone()).with_transfer_guard(guard.clone());
        CatalogAgentModule::compose(
            &self.config.catalog(),
            self.config.cache(),
            self.root,
            self.shared.events.event_sink(),
            &ports,
            &self.extensions.frozen,
        )
        .await
    }

    pub async fn negotiation(
        &self,
        catalog: &CatalogAgentModule,
    ) -> Outcome<negotiation_agent::setup::AgentModule> {
        let ports = negotiation_agent::setup::AgentPorts {
            auth: self.auth.clone(),
            catalog: catalog.catalog_facade(),
        };
        negotiation_agent::setup::AgentModule::compose(
            &self.config.negotiation(),
            self.root,
            self.shared.events.event_sink(),
            &ports,
            &self.extensions.frozen,
        )
        .await
    }

    /// Binds `guard` to its dataplane.
    pub async fn transfer(
        &self,
        catalog: &CatalogAgentModule,
        negotiation: &negotiation_agent::setup::AgentModule,
        guard: &LateBoundTransferGuard,
    ) -> Outcome<transfer_agent::setup::AgentModule> {
        let cache = self.config.cache();
        let secrets = self.root.cache_secrets().await;
        let ports = transfer_agent::setup::AgentPorts {
            auth: self.auth.clone(),
            agreements: negotiation.agreement_facade(),
            policy_groups: negotiation.policy_groups(),
            remote_agreements: false,
            notices: AgreementNotices::open(cache, secrets.as_ref())?,
            catalog: catalog.catalog_facade(),
            connectors: catalog.local_connector_instances(),
            keystore: self.shared.stores.clone(),
        };
        let transfer = transfer_agent::setup::AgentModule::compose(
            &self.config.transfer(),
            self.root,
            self.shared.events.event_sink(),
            &ports,
            self.extensions,
        )
        .await?;
        guard.bind(transfer.active_transfer_guard());
        Ok(transfer)
    }
}
