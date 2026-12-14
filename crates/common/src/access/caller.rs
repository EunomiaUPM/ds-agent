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

//! Who calls, as doors 1 and 2 leave it in the request for every later stage to read.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::Extensions;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::oauth::UserInfo;
use ymir_data::entities::shared::participant::Model as Mates;

use crate::dsp_common::DspActor;
use crate::facades::grants_facade::VerifiedPeer;

/// The one "who calls" of every entry point.
#[derive(Debug, Clone)]
pub enum Caller {
    /// A local user over the management APIs, or the agent itself.
    User(UserInfo),
    /// A peer over the protocol: its verified token and, when known, its participant record.
    Peer {
        peer: VerifiedPeer,
        mate: Option<Mates>,
    },
    /// Whoever holds the token of one transfer, on the dataplane.
    Transfer { transfer_id: Urn },
    /// A registered dataplane calling back (DPS).
    DataPlane { id: String },
    /// Nobody: a public route.
    Anonymous,
}

impl Caller {
    /// What the doors left: the caller itself, or the user a bare OAuth layer resolved.
    pub fn from_extensions(extensions: &Extensions) -> Outcome<Self> {
        if let Some(caller) = extensions.get::<Self>() {
            return Ok(caller.clone());
        }
        extensions
            .get::<UserInfo>()
            .cloned()
            .map(Self::User)
            .ok_or_else(|| Errors::crazy("no door resolved the caller"))
    }

    pub fn peer(&self) -> Outcome<&VerifiedPeer> {
        match self {
            Self::Peer { peer, .. } => Ok(peer),
            _ => Err(Errors::crazy("a peer endpoint was called by someone else")),
        }
    }

    pub fn user(&self) -> Outcome<&UserInfo> {
        match self {
            Self::User(user) => Ok(user),
            _ => Err(Errors::crazy("a user endpoint was called by someone else")),
        }
    }

    /// The caller as the actor a process authorizes; only users and peers act on processes.
    pub fn actor(&self) -> Outcome<DspActor> {
        match self {
            Self::Peer { peer, .. } => Ok(DspActor::peer(peer)),
            Self::User(user) => Ok(DspActor::user(user)),
            _ => Err(Errors::crazy("only users and peers act on processes")),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Caller {
    type Rejection = Errors;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Self::from_extensions(&parts.extensions)
    }
}
