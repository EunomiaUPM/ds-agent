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

use serde::{Deserialize, Serialize};

use super::NegotiationPeers;

/// The `negotiation` section.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct NegotiationConfig {
    /// Where the other agents are; without it, every agent is this process (the monolith).
    peers: Option<NegotiationPeers>,
}

impl NegotiationConfig {
    pub fn peers(&self) -> Option<&NegotiationPeers> {
        self.peers.as_ref()
    }
}
