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
use events::config::{EventsConfig, EventsConfigTrait};
use policy_api::AgreementLimits;
use serde::{Deserialize, Serialize};
use ymir_cache::entity::{CacheBackend, CacheConfig};
use ymir_client::config::{HostAliases, HostAliasesConfigTrait};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostConfig, HostSetConfig};
use ymir_core::config::loader::ConfigLoader;
use ymir_data::config::{DatabaseConfig, DatabaseConfigTrait};
use ymir_module_loader::config::{ConnectionConfig, ConnectionConfigTrait};
use ymir_oauth::config::{OauthConfig, OauthConfigTrait};
use ymir_vault::config::{VaultConfig, VaultConfigTrait};

use super::{NegotiationConfig, NegotiationPeers, NegotiationSettings};

/// The negotiation agent run on its own: defaults, then the YAML file, then the `EUNOMIA_DS_AGENT__…`
/// variables. The same flat file as the monolith; it reads only what it needs.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct NegotiationAgentConfig {
    address: ApiAddress,
    connection: ConnectionConfig,
    db: DatabaseConfig,
    vault: VaultConfig,
    oauth: OauthConfig,
    events: EventsConfig,
    /// Hosts reached by another name; only in development, empty by default.
    host_aliases: HostAliases,
    /// Where agreement notices and compiled groups are cached; none by default.
    cache: CacheConfig,
    /// The agreement limits.
    agreements: AgreementLimits,
    /// gRPC services bringing policy left operands.
    extensions: ExtensionsConfig,
    negotiation: NegotiationConfig,
}

impl Default for NegotiationAgentConfig {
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
            agreements: AgreementLimits::default(),
            extensions: ExtensionsConfig::default(),
            negotiation: NegotiationConfig::default(),
        }
    }
}

impl NegotiationAgentConfig {
    pub fn cache(&self) -> &CacheConfig {
        &self.cache
    }
    pub fn agreements(&self) -> &AgreementLimits {
        &self.agreements
    }
    pub fn extensions(&self) -> &ExtensionsConfig {
        &self.extensions
    }
    /// Where auth and catalog are; without peers in `negotiation`, at this agent's address.
    pub fn peers(&self) -> NegotiationPeers {
        self.negotiation
            .peers()
            .cloned()
            .unwrap_or_else(|| NegotiationPeers::all_at(&self.address))
    }
    /// What the negotiation agent runs with.
    pub fn settings(&self) -> NegotiationSettings {
        NegotiationSettings::new(&self.address, &self.agreements)
    }
}

impl ConfigLoader for NegotiationAgentConfig {
    const ENV_PREFIX: &'static str = "EUNOMIA_DS_AGENT";
}

impl AddressConfigTrait for NegotiationAgentConfig {
    fn address(&self) -> &ApiAddress {
        &self.address
    }
}

impl ConnectionConfigTrait for NegotiationAgentConfig {
    fn connection(&self) -> &ConnectionConfig {
        &self.connection
    }
}

impl DatabaseConfigTrait for NegotiationAgentConfig {
    fn db(&self) -> &DatabaseConfig {
        &self.db
    }
}

impl VaultConfigTrait for NegotiationAgentConfig {
    fn vault(&self) -> &VaultConfig {
        &self.vault
    }
}

impl OauthConfigTrait for NegotiationAgentConfig {
    fn oauth(&self) -> &OauthConfig {
        &self.oauth
    }
}

impl EventsConfigTrait for NegotiationAgentConfig {
    fn events(&self) -> &EventsConfig {
        &self.events
    }
}

impl HostAliasesConfigTrait for NegotiationAgentConfig {
    fn host_aliases(&self) -> &HostAliases {
        &self.host_aliases
    }
}
