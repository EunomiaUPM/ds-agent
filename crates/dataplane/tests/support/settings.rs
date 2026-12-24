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

//! What the dataplane runs with in tests.

use std::sync::Arc;

use dataplane::config::{DataplaneSettings, ProxyConfig};
use ymir_cache::entity::{CacheBackend, CacheConfig};
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_core::types::Live;

/// The agent at `http://localhost`, with the default `proxy` section.
pub fn transfer_config_fixture() -> Arc<DataplaneSettings> {
    settings(ProxyConfig::default())
}

/// The agent at `http://localhost` with `proxy` as given.
pub fn settings(proxy: ProxyConfig) -> Arc<DataplaneSettings> {
    let http = HostConfig {
        protocol: "http".to_string(),
        host: "localhost".to_string(),
        port: None,
        internal_port: None,
    };
    let address = ApiAddress::new(HostSetConfig { http, grpc: None }, "v1");
    let cache = CacheConfig {
        backend: CacheBackend::None,
        ..CacheConfig::default()
    };
    Arc::new(DataplaneSettings::new(&address, Live::new(proxy), &cache))
}
