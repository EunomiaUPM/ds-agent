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

use common::config::services::SsiAuthConfig;
use ymir_config::live::LiveView;
use ymir_config::traits::CommonConfigTrait;
use ymir_config::traits::{ApiConfigTrait, HostsConfigTrait, VerifyReqConfigTrait};
use ymir_config::types::CommonHostsConfig;
use ymir_vc::VcRequirement;

/// Hosts and API prefix the gatekeeper advertises, and the credentials it asks of every peer.
pub struct GnapGateKeeperConfig {
    hosts: CommonHostsConfig,
    api_path: String,
    // base_vcs: Vec<VcRequirement>,
    base_vcs: LiveView<Vec<VcRequirement>>,
}

impl From<&SsiAuthConfig> for GnapGateKeeperConfig {
    fn from(value: &SsiAuthConfig) -> Self {
        Self {
            hosts: value.common().hosts().clone(),
            api_path: value.common().get_api_version(),
            base_vcs: LiveView::fixed(value.get_requested_vcs().to_vec()),
        }
    }
}

impl HostsConfigTrait for GnapGateKeeperConfig {
    fn hosts(&self) -> &CommonHostsConfig {
        &self.hosts
    }
}

impl GnapGateKeeperConfig {
    pub fn get_api_path(&self) -> &str {
        &self.api_path
    }
    // pub fn base_vcs(&self) -> &[VcRequirement] {
    //     &self.base_vcs
    // }
    pub fn base_vcs(&self) -> Vec<VcRequirement> {
        self.base_vcs.get()
    }
    /// Reads the requested credentials from the runtime config.
    pub fn with_live_vcs(mut self, vcs: LiveView<Vec<VcRequirement>>) -> Self {
        self.base_vcs = vcs;
        self
    }
}
