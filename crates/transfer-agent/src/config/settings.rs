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

use dataplane::config::{DataplaneSettings, ProxyConfig};
use ymir_cache::entity::CacheConfig;
use ymir_core::config::address::ApiAddress;
use ymir_core::types::Live;

/// What the transfer agent and its dataplane run with: the agent's address, the `proxy` section
/// (editable at runtime) and the cache of agreement notices, policy groups and processes.
#[derive(Clone, Debug)]
pub struct AgentSettings {
    address: ApiAddress,
    proxy: Live<ProxyConfig>,
    cache: CacheConfig,
}

impl AgentSettings {
    pub fn new(address: &ApiAddress, proxy: Live<ProxyConfig>, cache: &CacheConfig) -> Self {
        Self {
            address: address.clone(),
            proxy,
            cache: cache.clone(),
        }
    }
    pub fn address(&self) -> &ApiAddress {
        &self.address
    }
    /// The `proxy` section, live: what changes at runtime reaches the dataplane.
    pub fn proxy(&self) -> &Live<ProxyConfig> {
        &self.proxy
    }
    pub fn cache(&self) -> &CacheConfig {
        &self.cache
    }
    /// What the dataplane runs with, at the agent's address.
    pub fn dataplane(&self) -> DataplaneSettings {
        DataplaneSettings::new(&self.address, self.proxy.clone(), &self.cache)
    }
}
