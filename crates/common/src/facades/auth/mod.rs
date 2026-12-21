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

//! What the auth agent gives the other agents: the participants a user sees, the GNAP tokens with
//! the peers and the registry of published datasets. [`AuthPorts`] bundles them; the remote
//! adapters call the auth agent over HTTP, the in-process ones live in the `auth` crate.

pub mod grants;
pub mod participants;
pub mod registry;

use std::sync::Arc;

use ymir_core::config::address::ApiAddress;
use ymir_vault::VaultTrait;

use crate::access::TckGrants;
use crate::tck::TckPeer;
use grants::{GrantsFacadeTrait, GrantsRemoteFacade};
use participants::{ParticipantsFacadeTrait, ParticipantsRemoteFacade};
use registry::{RegistryFacadeTrait, RegistryRemoteFacade};

/// Auth agent ports an agent depends on, local or remote.
#[derive(Clone)]
pub struct AuthPorts {
    pub participants: Arc<dyn ParticipantsFacadeTrait>,
    pub grants: Arc<dyn GrantsFacadeTrait>,
    pub registry: Arc<dyn RegistryFacadeTrait>,
}

impl AuthPorts {
    /// Microservices: every port calls the auth agent at `auth` over HTTP, with the deployment's
    /// service token from `vault`.
    pub fn remote(auth: &ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self {
            participants: Arc::new(ParticipantsRemoteFacade::new(auth.clone(), vault.clone())),
            grants: Arc::new(GrantsRemoteFacade::new(auth.clone(), vault.clone())),
            registry: Arc::new(RegistryRemoteFacade::new(auth.clone(), vault)),
        }
    }

    /// The same ports, with grants that also know the TCK when TCK mode is on (never in prod).
    pub fn with_tck(mut self, is_prod: bool) -> Self {
        self.grants = TckGrants::wrap(self.grants, TckPeer::enabled_for(is_prod));
        self
    }
}
