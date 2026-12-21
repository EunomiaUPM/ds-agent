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

use events::config::{EventsConfig, EventsConfigTrait};
use serde::{Deserialize, Serialize};
use ymir_client::config::{HostAliases, HostAliasesConfigTrait};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostConfig, HostSetConfig};
use ymir_core::config::loader::ConfigLoader;
use ymir_data::config::{DatabaseConfig, DatabaseConfigTrait};
use ymir_module_loader::config::{ConnectionConfig, ConnectionConfigTrait};
use ymir_oauth::config::{OauthConfig, OauthConfigTrait};
use ymir_vault::config::{VaultConfig, VaultConfigTrait};

use super::AuthConfig;

/// The auth agent run on its own: defaults, then the YAML file, then the `EUNOMIA_DS_AGENT__…`
/// variables. The same flat file as the monolith; it reads only what it needs.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct AuthAgentConfig {
    address: ApiAddress,
    connection: ConnectionConfig,
    db: DatabaseConfig,
    vault: VaultConfig,
    oauth: OauthConfig,
    events: EventsConfig,
    /// Hosts reached by another name; only in development, empty by default.
    host_aliases: HostAliases,
    /// The OpenAPI document of the API.
    openapi_path: String,
    auth: AuthConfig,
}

impl Default for AuthAgentConfig {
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
            openapi_path: "./static/specs/openapi/merged_openapi.json".to_string(),
            auth: AuthConfig::default(),
        }
    }
}

impl AuthAgentConfig {
    pub fn openapi_path(&self) -> &str {
        &self.openapi_path
    }
    pub fn auth(&self) -> &AuthConfig {
        &self.auth
    }
}

impl ConfigLoader for AuthAgentConfig {
    const ENV_PREFIX: &'static str = "EUNOMIA_DS_AGENT";
}

impl AddressConfigTrait for AuthAgentConfig {
    fn address(&self) -> &ApiAddress {
        &self.address
    }
}

impl ConnectionConfigTrait for AuthAgentConfig {
    fn connection(&self) -> &ConnectionConfig {
        &self.connection
    }
}

impl DatabaseConfigTrait for AuthAgentConfig {
    fn db(&self) -> &DatabaseConfig {
        &self.db
    }
}

impl VaultConfigTrait for AuthAgentConfig {
    fn vault(&self) -> &VaultConfig {
        &self.vault
    }
}

impl OauthConfigTrait for AuthAgentConfig {
    fn oauth(&self) -> &OauthConfig {
        &self.oauth
    }
}

impl EventsConfigTrait for AuthAgentConfig {
    fn events(&self) -> &EventsConfig {
        &self.events
    }
}

impl HostAliasesConfigTrait for AuthAgentConfig {
    fn host_aliases(&self) -> &HostAliases {
        &self.host_aliases
    }
}
