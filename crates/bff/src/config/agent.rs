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
use ymir_client::config::{HostAliases, HostAliasesConfigTrait};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostConfig, HostSetConfig};
use ymir_core::config::loader::ConfigLoader;
use ymir_data::config::{DatabaseConfig, DatabaseConfigTrait};
use ymir_module_loader::config::{ConnectionConfig, ConnectionConfigTrait};
use ymir_oauth::config::{OauthConfig, OauthConfigTrait};
use ymir_vault::config::{VaultConfig, VaultConfigTrait};

use super::{GatewayConfig, GatewaySettings};

/// The gateway run on its own: defaults, then the YAML file, then the `EUNOMIA_DS_AGENT__…`
/// variables. The same flat file as the monolith; it reads only what it needs.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct GatewayAgentConfig {
    address: ApiAddress,
    connection: ConnectionConfig,
    db: DatabaseConfig,
    vault: VaultConfig,
    oauth: OauthConfig,
    /// Hosts reached by another name; only in development, empty by default.
    host_aliases: HostAliases,
    gateway: GatewayConfig,
}

impl Default for GatewayAgentConfig {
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
            host_aliases: HostAliases::default(),
            gateway: GatewayConfig::default(),
        }
    }
}

impl GatewayAgentConfig {
    pub fn gateway(&self) -> &GatewayConfig {
        &self.gateway
    }
    /// What the gateway runs with.
    pub fn settings(&self) -> GatewaySettings {
        GatewaySettings::new(&self.address, &self.connection, &self.gateway)
    }
}

impl ConfigLoader for GatewayAgentConfig {
    const ENV_PREFIX: &'static str = "EUNOMIA_DS_AGENT";
}

impl AddressConfigTrait for GatewayAgentConfig {
    fn address(&self) -> &ApiAddress {
        &self.address
    }
}

impl ConnectionConfigTrait for GatewayAgentConfig {
    fn connection(&self) -> &ConnectionConfig {
        &self.connection
    }
}

impl DatabaseConfigTrait for GatewayAgentConfig {
    fn db(&self) -> &DatabaseConfig {
        &self.db
    }
}

impl VaultConfigTrait for GatewayAgentConfig {
    fn vault(&self) -> &VaultConfig {
        &self.vault
    }
}

impl OauthConfigTrait for GatewayAgentConfig {
    fn oauth(&self) -> &OauthConfig {
        &self.oauth
    }
}

impl HostAliasesConfigTrait for GatewayAgentConfig {
    fn host_aliases(&self) -> &HostAliases {
        &self.host_aliases
    }
}
