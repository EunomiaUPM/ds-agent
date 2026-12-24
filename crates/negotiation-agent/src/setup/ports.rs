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
use common_access::facades::catalog::CatalogFacadeTrait;
use common_access::facades::catalog::remote::CatalogRemoteFacade;
use ymir_module_loader::RootContext;
use ymir_module_loader::config::ConnectionConfigTrait;

use crate::config::AgentConfig;

#[derive(Clone)]
pub struct AgentPorts {
    pub auth: AuthPorts,
    pub catalog: Arc<dyn CatalogFacadeTrait>,
}

impl AgentPorts {
    /// Every agent through its API, with the service token of the vault.
    pub fn remote(config: &AgentConfig, root: &RootContext) -> Self {
        let peers = config.peers();
        let is_prod = config.connection().is_prod;
        Self {
            auth: AuthPorts::remote(&peers.auth, root.vault.clone()).with_tck(is_prod),
            catalog: Arc::new(CatalogRemoteFacade::new(&peers.catalog, root.vault.clone())),
        }
    }
}
