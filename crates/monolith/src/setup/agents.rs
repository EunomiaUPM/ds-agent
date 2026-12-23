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
use common_access::facades::auth::AuthPorts;
use connector::LateBoundTransferGuard;
use negotiation_agent::setup::{NegotiationAgentModule, NegotiationPorts};
use transfer_agent::setup::{TransferAgentModule, TransferPorts};
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;

use super::extensions::Extensions;
use super::shared::Shared;
use crate::DsAgentConfig;

/// What all of them are composed with.
pub(super) struct Agents<'a> {
    pub config: &'a DsAgentConfig,
    pub root: &'a RootContext,
    pub shared: &'a Shared,
    pub auth: &'a AuthPorts,
    pub extensions: &'a Extensions,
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
    ) -> Outcome<NegotiationAgentModule> {
        let ports = NegotiationPorts::local(self.auth.clone(), catalog.catalog_facade());
        NegotiationAgentModule::compose(
            &self.config.negotiation(),
            self.config.cache(),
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
        negotiation: &NegotiationAgentModule,
        guard: &LateBoundTransferGuard,
    ) -> Outcome<TransferAgentModule> {
        let config = self.config.transfer();
        let ports = TransferPorts::local(
            &config,
            self.root,
            self.shared.events.event_sink(),
            &self.extensions.frozen,
            &self.extensions.transfer,
            self.auth.clone(),
            negotiation.agreement_facade(),
            negotiation.policy_groups(),
            catalog.catalog_facade(),
            catalog.local_connector_instances(),
            Some(self.shared.stores.clone()),
        )
        .await?;
        if let Some(dataplane) = ports.dataplane_module() {
            guard.bind(dataplane.active_transfer_guard());
        }
        TransferAgentModule::compose(
            &config,
            self.root,
            self.shared.events.event_sink(),
            &ports,
            &self.extensions.frozen,
        )
    }
}
