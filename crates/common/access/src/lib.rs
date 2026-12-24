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

//! Doors 1 (identity) and 2 (scope) of every request, mounted in one line per router.
//!
//! A router declares its doors with an [`Access`] layer; the layer leaves one [`Caller`] in the
//! request, which validation and policy read. A failed door answers through one map
//! ([`DoorFailure::respond`]), per [`EntryKind`]. Verifying tokens stays in auth and ymir-oauth.
//!
//! ```rust,ignore
//! use crate::{Access, Caller};
//!
//! Router::new().route("/dsp/...", post(handler)).layer(Access::peer(&ports.auth));
//! Router::new().route("/api/...", get(handler)).route_layer(Access::management(validator));
//!
//! async fn handler(caller: Caller) { /* ... */ }
//! ```
//!
//! In TCK mode the composition wraps the grants with [`TckGrants`]; no door knows the TCK.

pub mod agent_client;
pub mod caller;
pub mod facades;
pub mod failure;
pub mod layers;
pub mod registered_dataset;
pub mod tck;

use std::sync::Arc;

use tower::Layer;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::facades::auth::AuthPorts;

pub use agent_client::AgentClient;
pub use caller::Caller;
pub use failure::{DoorFailure, EntryKind};
pub use layers::{
    AccessService, DoorTrait, MockTransferTokenVerifierTrait, TransferTokenVerifierTrait,
};
pub use tck::TckGrants;

use layers::{ManagementDoor, PeerDoor, PublicDoor, TransferTokenDoor};

/// The doors a router declares: an axum layer that leaves a `Caller` in the request.
#[derive(Clone)]
pub struct Access {
    door: Arc<dyn DoorTrait>,
}

impl Access {
    /// DSP negotiation and transfer: a GNAP token whose grant covers the endpoint.
    pub fn peer(auth: &AuthPorts) -> Self {
        Self::peer_at(auth, EntryKind::DspProcess)
    }

    /// DSP catalog: like `peer`, answering 401 instead of 404.
    pub fn catalog(auth: &AuthPorts) -> Self {
        Self::peer_at(auth, EntryKind::DspCatalog)
    }

    /// Management APIs: the user's OAuth token.
    pub fn management(validator: Arc<dyn OauthTokenValidatorTrait>) -> Self {
        Self::door(ManagementDoor { validator })
    }

    /// Dataplane data requests: the token of the transfer the path names.
    pub fn transfer_token(verifier: Arc<dyn TransferTokenVerifierTrait>) -> Self {
        Self::door(TransferTokenDoor { verifier })
    }

    /// Public routes: both doors open on purpose.
    pub fn public() -> Self {
        Self::door(PublicDoor)
    }

    /// Any other door, such as a test double.
    pub fn door(door: impl DoorTrait + 'static) -> Self {
        Self {
            door: Arc::new(door),
        }
    }

    fn peer_at(auth: &AuthPorts, entry: EntryKind) -> Self {
        Self::door(PeerDoor {
            grants: auth.grants.clone(),
            participants: auth.participants.clone(),
            entry,
        })
    }
}

impl<S> Layer<S> for Access {
    type Service = AccessService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        AccessService {
            door: self.door.clone(),
            inner,
        }
    }
}

#[cfg(test)]
mod tests;
