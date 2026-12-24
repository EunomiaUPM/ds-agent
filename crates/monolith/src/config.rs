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

use auth::config::AuthConfig;
use bff::config::{GatewayConfig, GatewaySettings};
use catalog_agent::config::CatalogConfig;
use common_extensions::ExtensionsConfig;
use dataplane::config::ProxyConfig;
use events::config::{EventsConfig, EventsConfigTrait};
use policy_api::AgreementLimits;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ymir_cache::entity::{CacheBackend, CacheConfig};
use ymir_client::config::{HostAliases, HostAliasesConfigTrait};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostConfig, HostSetConfig};
use ymir_core::config::loader::ConfigLoader;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::Live;
use ymir_data::config::{DatabaseConfig, DatabaseConfigTrait};
use ymir_module_loader::config::{ConnectionConfig, ConnectionConfigTrait};
use ymir_oauth::config::{OauthConfig, OauthConfigTrait};
use ymir_vault::config::{VaultConfig, VaultConfigTrait};

/// The monolith's config: defaults, then the YAML file, then the `EUNOMIA_DS_AGENT__…` variables.
/// Every agent is this process, so no section names another agent's address.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct DsAgentConfig {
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
    /// Agreement notices, policy groups, catalog projections and dataplane processes; none by
    /// default.
    cache: CacheConfig,
    agreements: AgreementLimits,
    /// gRPC services bringing policy left operands, and remote data planes.
    extensions: ExtensionsConfig,
    /// The data proxy; editable at runtime.
    proxy: Live<ProxyConfig>,
    auth: AuthConfig,
    catalog: CatalogConfig,
    gateway: GatewayConfig,
}

impl Default for DsAgentConfig {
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
            cache: CacheConfig {
                backend: CacheBackend::None,
                ..CacheConfig::default()
            },
            agreements: AgreementLimits::default(),
            extensions: ExtensionsConfig::default(),
            proxy: Live::default(),
            auth: AuthConfig::default(),
            catalog: CatalogConfig::default(),
            gateway: GatewayConfig::default(),
        }
    }
}

impl DsAgentConfig {
    /// As the extensions read their sections, and as root sees what it booted with.
    pub fn to_json(&self) -> Outcome<Value> {
        serde_json::to_value(self)
            .map_err(|e| Errors::crazy("config does not serialize").with_source(e))
    }
    pub fn openapi_path(&self) -> &str {
        &self.openapi_path
    }
    pub fn cache(&self) -> &CacheConfig {
        &self.cache
    }
    pub fn agreements(&self) -> &AgreementLimits {
        &self.agreements
    }
    pub fn extensions(&self) -> &ExtensionsConfig {
        &self.extensions
    }
    pub fn proxy(&self) -> &Live<ProxyConfig> {
        &self.proxy
    }
    pub fn auth(&self) -> &AuthConfig {
        &self.auth
    }
    /// What the catalog runs with; its peers are this process.
    pub fn catalog(&self) -> catalog_agent::config::AgentSettings {
        catalog_agent::config::AgentSettings::new(&self.address, &self.catalog, &self.cache)
    }
    pub fn negotiation(&self) -> negotiation_agent::config::AgentSettings {
        negotiation_agent::config::AgentSettings::new(&self.address, &self.agreements, &self.cache)
    }
    pub fn transfer(&self) -> transfer_agent::config::AgentSettings {
        transfer_agent::config::AgentSettings::new(&self.address, self.proxy.clone(), &self.cache)
    }
    pub fn gateway(&self) -> GatewaySettings {
        GatewaySettings::new(&self.address, &self.connection, &self.gateway)
    }
}

impl ConfigLoader for DsAgentConfig {
    const ENV_PREFIX: &'static str = "EUNOMIA_DS_AGENT";
}

impl AddressConfigTrait for DsAgentConfig {
    fn address(&self) -> &ApiAddress {
        &self.address
    }
}

impl ConnectionConfigTrait for DsAgentConfig {
    fn connection(&self) -> &ConnectionConfig {
        &self.connection
    }
}

impl DatabaseConfigTrait for DsAgentConfig {
    fn db(&self) -> &DatabaseConfig {
        &self.db
    }
}

impl VaultConfigTrait for DsAgentConfig {
    fn vault(&self) -> &VaultConfig {
        &self.vault
    }
}

impl OauthConfigTrait for DsAgentConfig {
    fn oauth(&self) -> &OauthConfig {
        &self.oauth
    }
}

impl EventsConfigTrait for DsAgentConfig {
    fn events(&self) -> &EventsConfig {
        &self.events
    }
}

impl HostAliasesConfigTrait for DsAgentConfig {
    fn host_aliases(&self) -> &HostAliases {
        &self.host_aliases
    }
}
