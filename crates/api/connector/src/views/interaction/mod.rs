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

//! Connector interaction lifecycles (`PULL` and `PUSH`), their retries and PEP cache overrides.

pub mod pull;
pub mod push;

pub use pull::*;
pub use push::*;

use serde::{Deserialize, Serialize};

/// Maximum `policyCacheTtlSecs` accepted on an interaction lifecycle (`3600` seconds = 1 hour).
pub const MAX_POLICY_CACHE_TTL_SECS: u64 = 3_600;

/// Whether a transfer stays open indefinitely or auto-completes once fulfilled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum TransferLifetime {
    /// Open-ended channel until an explicit DSP completion or termination message arrives.
    #[default]
    Infinite,
    /// Single-shot / self-completing transfer: signals `Completed` once its delivery succeeds.
    Finite,
}

/// Top-level interaction mode of a connector.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode")]
pub enum InteractionConfig {
    #[serde(rename = "PULL")]
    Pull(PullLifecycle),

    #[serde(rename = "PUSH")]
    Push(PushLifecycle),
}

impl InteractionConfig {
    /// Whether transfers using this interaction stay open (`Infinite`) or self-complete (`Finite`).
    pub fn lifetime(&self) -> TransferLifetime {
        match self {
            Self::Pull(lc) => lc.lifetime,
            Self::Push(lc) => lc.lifetime,
        }
    }

    /// Optional per-connector override of consecutive transient delivery retries.
    pub fn max_retries(&self) -> Option<u32> {
        match self {
            Self::Pull(lc) => lc.max_retries,
            Self::Push(lc) => lc.max_retries,
        }
    }

    /// Optional per-connector override of the dataplane PEP L1 cache TTL in seconds (`0` = live).
    pub fn policy_cache_ttl_secs(&self) -> Option<u64> {
        match self {
            Self::Pull(lc) => lc.policy_cache_ttl_secs,
            Self::Push(lc) => lc.policy_cache_ttl_secs,
        }
    }
}
