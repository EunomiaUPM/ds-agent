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

use serde::{Deserialize, Serialize};
use ymir_core::config::address::ApiAddress;

use super::{CatalogPeers, DatahubConfig, FederationConfig, GovernanceConfig};

/// The `catalog` section.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct CatalogConfig {
    /// Folder of the policy templates seeded at boot; `/` without one.
    policy_templates_folder: Option<String>,
    datahub: Option<DatahubConfig>,
    governance: GovernanceConfig,
    /// Where the other agents are; without it, every agent is this process (the monolith).
    peers: Option<CatalogPeers>,
    /// The federated catalog this agent enrolls in; none without it.
    federation: Option<FederationConfig>,
}

impl CatalogConfig {
    pub fn policy_templates_folder(&self) -> &str {
        self.policy_templates_folder.as_deref().unwrap_or("/")
    }
    pub fn datahub(&self) -> Option<&DatahubConfig> {
        self.datahub.as_ref()
    }
    pub fn governance(&self) -> &GovernanceConfig {
        &self.governance
    }
    /// Without peers, every agent is at `address`.
    pub fn peers_at(&self, address: &ApiAddress) -> CatalogPeers {
        self.peers
            .clone()
            .unwrap_or_else(|| CatalogPeers::all_at(address))
    }
    pub fn federation(&self) -> Option<&FederationConfig> {
        self.federation.as_ref()
    }
}
