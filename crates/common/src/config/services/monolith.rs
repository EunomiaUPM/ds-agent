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
use ymir_core::errors::Outcome;

use crate::config::services::traits::MonolithConfigTrait;
use crate::config::types::cache::CacheConfig;
use crate::config::types::traits::{CacheConfigTrait, GlobalConfigLoader};
use ymir_config::traits::{CommonConfigTrait, ConfigLoader};
use ymir_config::types::CommonConfig;

/// `monolith` section: drives the process when every agent runs together.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MonolithConfig {
    common: CommonConfig,
    #[serde(default)]
    pub cache: CacheConfig,
    /// gRPC services bringing policy left operands (block B9).
    #[serde(default)]
    extensions: ExtensionsConfig,
}

impl MonolithConfig {
    /// Monolith config with the given common section and no cache.
    pub fn new(common_config: CommonConfig) -> Self {
        Self {
            common: common_config,
            cache: CacheConfig::default(),
            extensions: ExtensionsConfig::default(),
        }
    }
}

impl MonolithConfig {
    pub fn extensions(&self) -> &ExtensionsConfig {
        &self.extensions
    }
}

impl ConfigLoader for MonolithConfig {
    fn load(env_file: &str) -> Outcome<Self> {
        Self::global_load(env_file)
            .map(|data| data.monolith().clone())
            .or_else(|_| Self::local_load(env_file))
    }
}

impl MonolithConfigTrait for MonolithConfig {}

impl CommonConfigTrait for MonolithConfig {
    fn common(&self) -> &CommonConfig {
        &self.common
    }
}
impl CacheConfigTrait for MonolithConfig {
    fn cache_config(&self) -> &CacheConfig {
        &self.cache
    }
}
