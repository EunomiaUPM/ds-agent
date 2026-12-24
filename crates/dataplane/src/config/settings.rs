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

use std::sync::Arc;

use ymir_cache::entity::CacheConfig;
use ymir_core::config::address::ApiAddress;
use ymir_core::types::Live;

use super::ProxyConfig;

/// What the dataplane runs with: the transfer agent's address, the `proxy` section in use and the
/// cache of processes.
#[derive(Clone, Debug)]
pub struct DataplaneSettings {
    address: ApiAddress,
    proxy: Live<ProxyConfig>,
    cache: CacheConfig,
}

impl DataplaneSettings {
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
    /// The `proxy` section in use now.
    pub fn proxy(&self) -> Arc<ProxyConfig> {
        self.proxy.get()
    }
    pub fn cache(&self) -> &CacheConfig {
        &self.cache
    }
}
