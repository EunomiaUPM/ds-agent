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

use crate::extensions::ExtensionsConfig;
use serde::{Deserialize, Serialize};
use ymir_config::traits::ConnectionConfigTrait;
use ymir_config::types::ConnectionConfig;
use ymir_core::errors::Outcome;

use crate::config::services::traits::CatalogConfigTrait;
use crate::config::types::agreement_limits::AgreementLimits;
use crate::config::types::cache::CacheConfig;
use crate::config::types::min_known_config::MinKnownConfig;
use crate::config::types::traits::{CacheConfigTrait, GlobalConfigLoader};
use crate::config::types::{DatahubConfig, FederatedCatalogConfig};
use ymir_config::traits::{CommonConfigTrait, ConfigLoader};
use ymir_config::types::CommonConfig;

/// `catalog` section: catalog agent config.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct CatalogConfig {
    common: CommonConfig,
    cache: CacheConfig,
    policy_templates_folder: Option<String>,
    datahub: Option<DatahubConfig>,
    ssi_auth: MinKnownConfig,
    contracts: MinKnownConfig,
    /// gRPC services bringing policy left operands (block B9).
    #[serde(default)]
    extensions: ExtensionsConfig,
    /// The contracts agent's limits, for a catalog of its own: offers are checked when saved.
    #[serde(default)]
    agreements: AgreementLimits,
    /// What governance grants over a resource no policy governs.
    #[serde(default)]
    governance: GovernanceConfig,
    /// The Federated Catalog the console browses; without it the console lists the authority's
    /// participants.
    #[serde(default)]
    federated_catalog: Option<FederatedCatalogConfig>,
}

/// `catalog.governance`: open (default) grants every capability where no policy says otherwise;
/// closed grants nothing there, so only what a policy grants is reachable.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GovernanceConfig {
    #[serde(default)]
    pub default: GovernanceDefault,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GovernanceDefault {
    #[default]
    Open,
    Closed,
}

impl CatalogConfig {
    pub fn governance(&self) -> &GovernanceConfig {
        &self.governance
    }

    pub fn agreement_limits(&self) -> &AgreementLimits {
        &self.agreements
    }

    pub fn extensions(&self) -> &ExtensionsConfig {
        &self.extensions
    }

    pub fn federated_catalog(&self) -> Option<&FederatedCatalogConfig> {
        self.federated_catalog.as_ref()
    }
}

impl ConfigLoader for CatalogConfig {
    fn load(env_file: &str) -> Outcome<Self> {
        Self::global_load(env_file)
            .and_then(|data| data.catalog().cloned())
            .or_else(|_| Self::local_load(env_file))
    }
}

impl CommonConfigTrait for CatalogConfig {
    fn common(&self) -> &CommonConfig {
        &self.common
    }
}

impl CacheConfigTrait for CatalogConfig {
    fn cache_config(&self) -> &CacheConfig {
        &self.cache
    }
}

impl CatalogConfigTrait for CatalogConfig {
    fn contracts(&self) -> &MinKnownConfig {
        &self.contracts
    }
    fn ssi_auth(&self) -> &MinKnownConfig {
        &self.ssi_auth
    }
    fn cache(&self) -> &CacheConfig {
        &self.cache
    }
    fn is_datahub(&self) -> bool {
        self.datahub.is_some()
    }

    fn get_policy_templates_folder(&self) -> &str {
        self.policy_templates_folder.as_deref().unwrap_or("/")
    }
}

impl ConnectionConfigTrait for CatalogConfig {
    fn connection(&self) -> &ConnectionConfig {
        self.common.connection()
    }
}
