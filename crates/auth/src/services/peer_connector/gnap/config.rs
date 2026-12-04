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

use common::config::services::SsiAuthConfig;
use common::config::types::traits::EntityClientTrait;
use common::config::types::EntityClientConfig;
use ymir_config::traits::CommonConfigTrait;
use ymir_config::traits::{ApiConfigTrait, HostsConfigTrait};
use ymir_config::live::LiveView;
use ymir_config::types::CommonHostsConfig;

/// Hosts and API prefix the peer connector uses in its requests.
pub struct GnapPeerConnectorConfig {
    hosts: CommonHostsConfig,
    client: EntityClientConfig,
    /// `client.class_id`, or the runtime one.
    class_id: LiveView<String>,
    api_path: String,
}

impl From<&SsiAuthConfig> for GnapPeerConnectorConfig {
    fn from(value: &SsiAuthConfig) -> Self {
        GnapPeerConnectorConfig {
            hosts: value.common().hosts().clone(),
            client: value.client_config().clone(),
            class_id: LiveView::fixed(value.client_config().class_id.clone()),
            api_path: value.common().get_api_version(),
        }
    }
}

impl HostsConfigTrait for GnapPeerConnectorConfig {
    fn hosts(&self) -> &CommonHostsConfig {
        &self.hosts
    }
}

impl EntityClientTrait for GnapPeerConnectorConfig {
    fn client_config(&self) -> &EntityClientConfig {
        &self.client
    }
    fn get_clas_id(&self) -> String {
        self.class_id.get()
    }
}

impl GnapPeerConnectorConfig {
    /// Reads `class_id` from the runtime config.
    pub fn with_live_class_id(mut self, class_id: LiveView<String>) -> Self {
        self.class_id = class_id;
        self
    }

    pub fn get_api_path(&self) -> &str {
        &self.api_path
    }
}
