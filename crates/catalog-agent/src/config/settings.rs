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

use ymir_core::config::address::ApiAddress;

use super::{CatalogConfig, CatalogPeers, FederationConfig, GovernanceConfig};

/// What the catalog runs with: its own address, the other agents and the `catalog` section.
#[derive(Clone, Debug)]
pub struct CatalogSettings {
    address: ApiAddress,
    peers: CatalogPeers,
    section: CatalogConfig,
}

impl CatalogSettings {
    /// Without peers in `catalog`, every agent is at `address`.
    pub fn new(address: &ApiAddress, section: &CatalogConfig) -> Self {
        let peers = section
            .peers()
            .cloned()
            .unwrap_or_else(|| CatalogPeers::all_at(address));
        Self {
            address: address.clone(),
            peers,
            section: section.clone(),
        }
    }
    pub fn address(&self) -> &ApiAddress {
        &self.address
    }
    pub fn auth(&self) -> &ApiAddress {
        &self.peers.auth
    }
    /// The negotiation agent, whose DSP base the catalog announces.
    pub fn contracts(&self) -> &ApiAddress {
        &self.peers.contracts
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
