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

//! In-memory [`LeaseBackendTrait`] for single-process tests without external infrastructure.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::relay::lease::{LeaseBackendTrait, LeaseRenewOutcome};

struct MemoryLease {
    owner: String,
    expires_at: Instant,
}

#[derive(Default)]
pub struct MemoryLeaseBackend {
    entries: Mutex<HashMap<String, MemoryLease>>,
}

impl MemoryLeaseBackend {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait::async_trait]
impl LeaseBackendTrait for MemoryLeaseBackend {
    async fn acquire(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> bool {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(dataplane_id) {
            if existing.expires_at > now && existing.owner != owner_token {
                return false;
            }
        }
        guard.insert(
            dataplane_id.to_string(),
            MemoryLease {
                owner: owner_token.to_string(),
                expires_at: now + Duration::from_millis(ttl_ms),
            },
        );
        true
    }

    async fn renew(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> LeaseRenewOutcome {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        match guard.get_mut(dataplane_id) {
            Some(entry) if entry.owner == owner_token && entry.expires_at > now => {
                entry.expires_at = now + Duration::from_millis(ttl_ms);
                LeaseRenewOutcome::Renewed
            }
            _ => LeaseRenewOutcome::LostOwnership,
        }
    }

    async fn release(&self, dataplane_id: &str, owner_token: &str) {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if guard
            .get(dataplane_id)
            .is_some_and(|entry| entry.owner == owner_token)
        {
            guard.remove(dataplane_id);
        }
    }
}
