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

//! In-memory [`DeliveryTrackerBackendTrait`] for single-process tests and transient I/O fallback.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::proxy::tracker::{DeliveryTrackerBackendTrait, ReserveOutcome};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotState {
    InFlight,
    Done,
}

#[derive(Default)]
struct MemoryState {
    slots: HashMap<String, SlotState>,
    failures: HashMap<String, u32>,
}

#[derive(Default)]
pub struct InMemoryDeliveryTrackerBackend {
    state: Mutex<MemoryState>,
}

impl InMemoryDeliveryTrackerBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reserve_sync(&self, dataplane_id: &str) -> ReserveOutcome {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.slots.contains_key(dataplane_id) {
            ReserveOutcome::Exhausted
        } else {
            guard
                .slots
                .insert(dataplane_id.to_string(), SlotState::InFlight);
            ReserveOutcome::Reserved
        }
    }

    pub fn release_sync(&self, dataplane_id: &str) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.slots.get(dataplane_id) == Some(&SlotState::InFlight) {
            guard.slots.remove(dataplane_id);
        }
    }

    pub fn complete_sync(&self, dataplane_id: &str) -> bool {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.slots.get(dataplane_id) == Some(&SlotState::Done) {
            false
        } else {
            guard
                .slots
                .insert(dataplane_id.to_string(), SlotState::Done);
            true
        }
    }

    pub fn reset_failures_sync(&self, dataplane_id: &str) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.failures.remove(dataplane_id);
    }

    pub fn record_failure_sync(&self, dataplane_id: &str, max_retries: u32) -> bool {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let entry = guard.failures.entry(dataplane_id.to_string()).or_insert(0);
        *entry = entry.saturating_add(1);
        *entry > max_retries
    }
}

#[async_trait::async_trait]
impl DeliveryTrackerBackendTrait for InMemoryDeliveryTrackerBackend {
    fn try_complete_finite_slot_sync(&self, dataplane_id: &str) -> Option<bool> {
        Some(self.complete_sync(dataplane_id))
    }

    fn try_release_finite_slot_sync(&self, dataplane_id: &str) -> bool {
        self.release_sync(dataplane_id);
        true
    }

    fn try_record_transient_failure_sync(
        &self,
        dataplane_id: &str,
        max_retries: u32,
    ) -> Option<bool> {
        Some(self.record_failure_sync(dataplane_id, max_retries))
    }

    async fn reserve_finite_slot(&self, dataplane_id: &str) -> ReserveOutcome {
        self.reserve_sync(dataplane_id)
    }

    async fn release_finite_slot(&self, dataplane_id: &str) {
        self.release_sync(dataplane_id);
    }

    async fn complete_finite_slot(&self, dataplane_id: &str) -> bool {
        self.complete_sync(dataplane_id)
    }

    async fn record_success(&self, dataplane_id: &str) {
        self.reset_failures_sync(dataplane_id);
    }

    async fn record_transient_failure(&self, dataplane_id: &str, max_retries: u32) -> bool {
        self.record_failure_sync(dataplane_id, max_retries)
    }
}
