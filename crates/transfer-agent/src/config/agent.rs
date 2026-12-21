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

use common::extensions::ExtensionsConfig;
use dataplane::config::ProxyConfig;
use events::config::{EventsConfig, EventsConfigTrait};
use serde::{Deserialize, Serialize};
use ymir_cache::entity::{CacheBackend, CacheConfig};
use ymir_client::config::{HostAliases, HostAliasesConfigTrait};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostConfig, HostSetConfig};
use ymir_core::config::loader::ConfigLoader;
use ymir_core::types::Live;
use ymir_data::config::{DatabaseConfig, DatabaseConfigTrait};
use ymir_module_loader::config::{ConnectionConfig, ConnectionConfigTrait};
use ymir_oauth::config::{OauthConfig, OauthConfigTrait};
use ymir_vault::config::{VaultConfig, VaultConfigTrait};

use super::{TransferConfig, TransferPeers, TransferSettings};

/// The transfer agent run on its own: defaults, then the YAML file, then the `EUNOMIA_DS_AGENT__…`
/// variables. The same flat file as the monolith; it reads only what it needs.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct TransferAgentConfig {
    address: ApiAddress,
    connection: ConnectionConfig,
    db: DatabaseConfig,
    vault: VaultConfig,
    oauth: OauthConfig,
    events: EventsConfig,
    /// Hosts reached by another name; only in development, empty by default.
    host_aliases: HostAliases,
    /// Agreement notices, policy groups and dataplane processes; none by default.
    cache: CacheConfig,
    /// gRPC services bringing policy left operands.
    extensions: ExtensionsConfig,
    /// The data proxy of its dataplane; editable at runtime.
    proxy: Live<ProxyConfig>,
    transfer: TransferConfig,
}

impl Default for TransferAgentConfig {
    fn default() -> Self {
        let hosts = HostSetConfig {
            http: HostConfig::local(1100),
            grpc: None,
        };
        Self {
            address: ApiAddress::new(hosts, "v1"),
            connection: ConnectionConfig::default(),
            db: DatabaseConfig::default(),
            vault: VaultConfig::default(),
            oauth: OauthConfig::default(),
            events: EventsConfig::default(),
            host_aliases: HostAliases::default(),
            cache: CacheConfig {
                backend: CacheBackend::None,
                ..CacheConfig::default()
            },
            extensions: ExtensionsConfig::default(),
            proxy: Live::default(),
            transfer: TransferConfig::default(),
        }
    }
}

impl TransferAgentConfig {
    pub fn cache(&self) -> &CacheConfig {
        &self.cache
    }
    pub fn extensions(&self) -> &ExtensionsConfig {
        &self.extensions
    }
    pub fn proxy(&self) -> &Live<ProxyConfig> {
        &self.proxy
    }
    /// Where auth, catalog and negotiation are; without peers in `transfer`, at this address.
    pub fn peers(&self) -> TransferPeers {
        self.transfer
            .peers()
            .cloned()
            .unwrap_or_else(|| TransferPeers::all_at(&self.address))
    }
    /// What the transfer agent runs with.
    pub fn settings(&self) -> TransferSettings {
        TransferSettings::new(&self.address, self.proxy.clone(), &self.cache)
    }
}

impl ConfigLoader for TransferAgentConfig {
    const ENV_PREFIX: &'static str = "EUNOMIA_DS_AGENT";
}

impl AddressConfigTrait for TransferAgentConfig {
    fn address(&self) -> &ApiAddress {
        &self.address
    }
}

impl ConnectionConfigTrait for TransferAgentConfig {
    fn connection(&self) -> &ConnectionConfig {
        &self.connection
    }
}

impl DatabaseConfigTrait for TransferAgentConfig {
    fn db(&self) -> &DatabaseConfig {
        &self.db
    }
}

impl VaultConfigTrait for TransferAgentConfig {
    fn vault(&self) -> &VaultConfig {
        &self.vault
    }
}

impl OauthConfigTrait for TransferAgentConfig {
    fn oauth(&self) -> &OauthConfig {
        &self.oauth
    }
}

impl EventsConfigTrait for TransferAgentConfig {
    fn events(&self) -> &EventsConfig {
        &self.events
    }
}

impl HostAliasesConfigTrait for TransferAgentConfig {
    fn host_aliases(&self) -> &HostAliases {
        &self.host_aliases
    }
}
