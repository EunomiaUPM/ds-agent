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

use connector::config::ConnectorSettings;
use ymir_cache::entity::CacheConfig;
use ymir_core::config::address::ApiAddress;

use super::{CatalogConfig, CatalogPeers, FederationConfig, GovernanceConfig};

/// What the catalog runs with: its own address, the other agents, the `catalog` section and the
/// cache of its projections.
#[derive(Clone, Debug)]
pub struct AgentSettings {
    address: ApiAddress,
    peers: CatalogPeers,
    section: CatalogConfig,
    cache: CacheConfig,
}

impl AgentSettings {
    /// Without peers in `catalog`, every agent is at `address`.
    pub fn new(address: &ApiAddress, section: &CatalogConfig, cache: &CacheConfig) -> Self {
        let peers = section
            .peers()
            .cloned()
            .unwrap_or_else(|| CatalogPeers::all_at(address));
        Self {
            address: address.clone(),
            peers,
            section: section.clone(),
            cache: cache.clone(),
        }
    }
    pub fn address(&self) -> &ApiAddress {
        &self.address
    }
    pub fn auth(&self) -> &ApiAddress {
        &self.peers.auth
    }
    pub fn cache(&self) -> &CacheConfig {
        &self.cache
    }
    /// What the connector it hosts runs with.
    pub fn connector(&self) -> ConnectorSettings {
        ConnectorSettings::new(&self.address)
    }
    /// The negotiation agent, whose DSP base the catalog announces.
    pub fn contracts(&self) -> &ApiAddress {
        &self.peers.contracts
    }
    /// The transfer agent, which knows the connector instances in use.
    pub fn transfer(&self) -> Option<&ApiAddress> {
        self.peers.transfer.as_ref()
    }
    pub fn governance(&self) -> &GovernanceConfig {
        self.section.governance()
    }
    pub fn policy_templates_folder(&self) -> &str {
        self.section.policy_templates_folder()
    }
    pub fn federation(&self) -> Option<&FederationConfig> {
        self.section.federation()
    }
}
