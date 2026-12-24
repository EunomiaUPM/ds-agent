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

//! What the other agents give the gateway, over their APIs. Only when it runs alone: in the
//! monolith the process serves these surfaces itself.

use std::sync::Arc;

use auth_api::{ParticipantsFacadeTrait, ParticipantsRemoteFacade};
use common_web::public_refs::{PublicResolverTrait, RemotePublicResolver};
use ymir_core::config::address::{HostSetConfigTrait, Transport};
use ymir_module_loader::RootContext;

use crate::config::AgentConfig;

#[derive(Clone)]
pub struct AgentPorts {
    pub participants: Arc<dyn ParticipantsFacadeTrait>,
    /// Who resolves a public reference: agreements first, as in the monolith.
    pub public_resolvers: Vec<Arc<dyn PublicResolverTrait>>,
}

impl AgentPorts {
    /// Every agent through its API, with the service token of the vault.
    pub fn remote(config: &AgentConfig, root: &RootContext) -> Self {
        let settings = config.settings();
        let upstreams = settings.upstreams();
        let contracts = upstreams.contracts.hosts.url(Transport::Http);
        let catalog = upstreams.catalog.hosts.url(Transport::Http);
        Self {
            participants: Arc::new(ParticipantsRemoteFacade::new(
                upstreams.auth.clone(),
                root.vault.clone(),
            )),
            public_resolvers: vec![
                Arc::new(RemotePublicResolver::new(contracts)),
                Arc::new(RemotePublicResolver::new(catalog)),
            ],
        }
    }
}
