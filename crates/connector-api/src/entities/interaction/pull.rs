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

//! Pull lifecycle: the consumer fetches the data.

use crate::entities::interaction::TransferLifetime;
use crate::entities::resource::ProtocolSpec;
use serde::{Deserialize, Serialize};

/// Pull lifecycle: a single protocol spec used to fetch data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PullLifecycle {
    #[serde(default)]
    pub lifetime: TransferLifetime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_retries: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_cache_ttl_secs: Option<u64>,
    pub data_access: ProtocolSpec,
}

impl PullLifecycle {
    /// Creates an infinite `PULL` lifecycle inheriting agent defaults for retries and PEP TTL.
    pub fn new(data_access: ProtocolSpec) -> Self {
        Self {
            lifetime: TransferLifetime::Infinite,
            max_retries: None,
            policy_cache_ttl_secs: None,
            data_access,
        }
    }

    /// Overrides the dataplane PEP L1 policy/credential cache TTL (`Some(0)` disables caching).
    pub fn with_policy_cache_ttl_secs(mut self, secs: Option<u64>) -> Self {
        self.policy_cache_ttl_secs = secs;
        self
    }
}
