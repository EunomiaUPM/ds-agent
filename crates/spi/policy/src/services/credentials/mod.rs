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

//! Where the peer's verified credentials come from: auth verifies them when the peer connects and
//! answers which of them still hold, by participant (T2).

pub mod cached;
pub mod source;

pub use cached::{CachedCredentialSource, CachedPeerCredentials};
pub use source::CredentialSource;

use ymir_core::errors::Outcome;

use crate::entities::VerifiedCredential;

#[mockall::automock]
#[async_trait::async_trait]
pub trait PeerCredentialsTrait: Send + Sync {
    /// The credentials verified for `participant_id` that still hold; none is empty.
    async fn credentials(&self, participant_id: &str) -> Outcome<Vec<VerifiedCredential>>;
}
