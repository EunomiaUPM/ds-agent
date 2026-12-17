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

//! Push lifecycle: the provider sends the data.

use crate::entities::interaction::TransferLifetime;
use crate::entities::resource::ProtocolSpec;
use serde::{Deserialize, Serialize};

/// Push lifecycle: registers an upstream subscription and optionally tears it down on termination.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PushLifecycle {
    #[serde(default)]
    pub lifetime: TransferLifetime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_retries: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_cache_ttl_secs: Option<u64>,
    pub subscribe: ProtocolSpec,
    pub unsubscribe: Option<ProtocolSpec>,
}

impl PushLifecycle {
    /// Creates an infinite `PUSH` lifecycle inheriting agent defaults for retries and PEP TTL.
    pub fn new(subscribe: ProtocolSpec, unsubscribe: Option<ProtocolSpec>) -> Self {
        Self {
            lifetime: TransferLifetime::Infinite,
            max_retries: None,
            policy_cache_ttl_secs: None,
            subscribe,
            unsubscribe,
        }
    }

    /// Overrides the dataplane PEP L1 policy/credential cache TTL (`Some(0)` disables caching).
    pub fn with_policy_cache_ttl_secs(mut self, secs: Option<u64>) -> Self {
        self.policy_cache_ttl_secs = secs;
        self
    }
}
