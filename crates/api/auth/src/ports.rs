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

//! The ports of auth an agent needs, together.

use std::sync::Arc;

#[cfg(feature = "remote")]
use ymir_core::config::address::ApiAddress;
#[cfg(feature = "remote")]
use ymir_vault::VaultTrait;

use crate::{GrantsFacadeTrait, ParticipantsFacadeTrait, RegistryFacadeTrait};
#[cfg(feature = "remote")]
use crate::{GrantsRemoteFacade, ParticipantsRemoteFacade, RegistryRemoteFacade};

/// Auth agent ports an agent depends on, local or remote.
#[derive(Clone)]
pub struct AuthPorts {
    pub participants: Arc<dyn ParticipantsFacadeTrait>,
    pub grants: Arc<dyn GrantsFacadeTrait>,
    pub registry: Arc<dyn RegistryFacadeTrait>,
}

#[cfg(feature = "remote")]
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
}
