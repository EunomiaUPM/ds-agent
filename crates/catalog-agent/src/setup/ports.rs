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

//! What the other agents give this one: over their APIs when it runs alone, in-process in the
//! monolith.

use std::sync::Arc;

use common_access::facades::auth::AuthPorts;
use connector_api::ActiveTransferGuard;
use ymir_module_loader::config::ConnectionConfigTrait;
use ymir_module_loader::RootContext;

use crate::config::AgentConfig;

#[derive(Clone)]
pub struct AgentPorts {
    pub auth: AuthPorts,
    /// Asked before deleting a connector instance.
    pub transfer_guard: Option<Arc<dyn ActiveTransferGuard>>,
}

impl AgentPorts {
    /// Auth through its API, with the service token of the vault. Transfer answers no guard over
    /// the network, so an instance in use can be deleted.
    pub fn remote(config: &AgentConfig, root: &RootContext) -> Self {
        let settings = config.settings();
        let is_prod = config.connection().is_prod;
        Self {
            auth: AuthPorts::remote(settings.auth(), root.vault.clone()).with_tck(is_prod),
            transfer_guard: None,
        }
    }
}
