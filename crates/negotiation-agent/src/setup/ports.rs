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

//! Ports the negotiation agent consumes from other agents: in-process in the monolith,
//! over HTTP standalone.

use std::sync::Arc;

use common_access::facades::auth::AuthPorts;
use common_access::facades::catalog::CatalogFacadeTrait;
use common_access::facades::catalog::remote::CatalogRemoteFacade;
use ymir_module_loader::RootContext;

use crate::config::NegotiationPeers;

/// Ports the negotiation agent consumes: auth and the catalog's published contract.
#[derive(Clone)]
pub struct NegotiationPorts {
    pub auth: AuthPorts,
    pub catalog: Arc<dyn CatalogFacadeTrait>,
}

impl NegotiationPorts {
    /// Microservices: auth and catalog are reached through their APIs, with the vault's service
    /// token; `is_prod` turns the TCK peer off.
    pub fn remote(peers: &NegotiationPeers, is_prod: bool, root: &RootContext) -> Self {
        Self {
            auth: AuthPorts::remote(&peers.auth, root.vault.clone()).with_tck(is_prod),
            catalog: Arc::new(CatalogRemoteFacade::new(&peers.catalog, root.vault.clone())),
        }
    }

    /// Monolith: the auth module's adapters and the catalog module's contract, in-process.
    pub fn local(auth: AuthPorts, catalog: Arc<dyn CatalogFacadeTrait>) -> Self {
        Self { auth, catalog }
    }

    pub fn auth(&self) -> &AuthPorts {
        &self.auth
    }
}
