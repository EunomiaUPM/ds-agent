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

//! The credentials of a peer as every checkpoint gets them: from the port if the composition wired
//! one, and unknown, never absent, when it fails.

use std::sync::Arc;

use policy_spi::entities::{EvalContextBuilder, HeldCredentials};
use policy_spi::services::credentials::PeerCredentialsTrait;

/// Empty until the composition has a source; no policy reads credentials then.
#[derive(Clone, Default)]
pub struct CredentialSource {
    port: Option<Arc<dyn PeerCredentialsTrait>>,
}

impl CredentialSource {
    /// Binds a live [`PeerCredentialsTrait`] port for policy checkpoints.
    pub fn new(port: Arc<dyn PeerCredentialsTrait>) -> Self {
        Self { port: Some(port) }
    }

    /// Underlying credential port when wired, allowing PEPs to attach their own TTL cache.
    pub fn port(&self) -> Option<&Arc<dyn PeerCredentialsTrait>> {
        self.port.as_ref()
    }

    /// What `participant` holds now; none without a source.
    pub async fn of(&self, participant: &str) -> Option<HeldCredentials> {
        match self.port.as_ref()?.credentials(participant).await {
            Ok(held) => Some(HeldCredentials::Verified(held)),
            Err(e) => {
                tracing::warn!(participant, error = %e, "credentials could not be asked");
                Some(HeldCredentials::Unknown)
            }
        }
    }

    /// Adds to `cx` what its peer holds.
    pub async fn fill(&self, cx: &mut EvalContextBuilder) {
        let Some(peer) = cx.peer_id().map(String::from) else {
            return;
        };
        if let Some(held) = self.of(&peer).await {
            cx.held(held);
        }
    }
}
