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

//! Atomic single-shot quota reservation (`FINITE`) and consecutive transient-failure tracking
//! (`maxRetries`) across dataplane replicas over pluggable storage backends.

pub mod memory;
pub mod redis_backend;
pub mod sea_orm_backend;

use std::sync::Arc;

use sea_orm::DatabaseConnection;

use crate::proxy::tracker::memory::InMemoryDeliveryTrackerBackend;
use crate::proxy::tracker::redis_backend::RedisDeliveryTrackerBackend;
use crate::proxy::tracker::sea_orm_backend::SeaOrmDeliveryTrackerBackend;

/// Outcome of attempting to claim the single-shot execution slot of a `FINITE` transfer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReserveOutcome {
    /// This request owns the single-shot slot and may proceed upstream.
    Reserved,
    /// Another request is already in flight or has already completed the `FINITE` transfer.
    Exhausted,
}

/// Pluggable storage backend for `FINITE` single-shot slots and `maxRetries` failure counters.
#[mockall::automock]
#[async_trait::async_trait]
pub trait DeliveryTrackerBackendTrait: Send + Sync + 'static {
    /// Synchronous fast path for `complete_finite_slot`; `None` when the backend requires async I/O.
    fn try_complete_finite_slot_sync(&self, _dataplane_id: &str) -> Option<bool> {
        None
    }

    /// Synchronous fast path for `release_finite_slot`; `false` when async release must be spawned.
    fn try_release_finite_slot_sync(&self, _dataplane_id: &str) -> bool {
        false
    }

    /// Synchronous fast path for `record_transient_failure`; `None` when the backend requires async I/O.
    fn try_record_transient_failure_sync(
        &self,
        _dataplane_id: &str,
        _max_retries: u32,
    ) -> Option<bool> {
        None
    }

    /// Atomically claims the single-shot execution slot of a `FINITE` transfer.
    async fn reserve_finite_slot(&self, dataplane_id: &str) -> ReserveOutcome;
    /// Releases an in-flight `FINITE` slot without reopening a completed one.
    async fn release_finite_slot(&self, dataplane_id: &str);
    /// Marks a `FINITE` slot permanently `Done`, returning `true` once across all replicas.
    async fn complete_finite_slot(&self, dataplane_id: &str) -> bool;
    /// Resets consecutive transient failures after a healthy `2xx` delivery.
    async fn record_success(&self, dataplane_id: &str);
    /// Increments consecutive transient failures and reports whether `max_retries` was exceeded.
    async fn record_transient_failure(&self, dataplane_id: &str, max_retries: u32) -> bool;
}

/// Coordinates single-shot `FINITE` reservations and consecutive transient failures per dataplane id.
pub struct DeliveryTracker {
    backend: Arc<dyn DeliveryTrackerBackendTrait>,
}

impl Default for DeliveryTracker {
    fn default() -> Self {
        Self::in_memory()
    }
}

impl DeliveryTracker {
    /// Pure in-memory tracker for unit tests without external infrastructure.
    pub fn in_memory() -> Self {
        Self::with_backend(Arc::new(InMemoryDeliveryTrackerBackend::new()))
    }

    /// PostgreSQL-backed tracker safe across horizontally scaled dataplane replicas without Redis.
    pub fn with_postgres(db: DatabaseConnection) -> Self {
        Self::with_backend(Arc::new(SeaOrmDeliveryTrackerBackend::new(db)))
    }

    /// Redis-backed tracker safe across horizontally scaled dataplane replicas.
    pub fn with_redis(conn: redis::aio::MultiplexedConnection) -> Self {
        Self::with_backend(Arc::new(RedisDeliveryTrackerBackend::new(conn)))
    }

    /// Tracker backed by a custom [`DeliveryTrackerBackendTrait`] adapter.
    pub fn with_backend(backend: Arc<dyn DeliveryTrackerBackendTrait>) -> Self {
        Self { backend }
    }

    /// Synchronous `FINITE` completion shortcut when backed by local memory (`Stream::poll_next`).
    pub fn try_complete_finite_slot_sync(&self, dataplane_id: &str) -> Option<bool> {
        self.backend.try_complete_finite_slot_sync(dataplane_id)
    }

    /// Synchronous `FINITE` slot release shortcut when backed by local memory (`Drop`).
    pub fn try_release_finite_slot_sync(&self, dataplane_id: &str) -> bool {
        self.backend.try_release_finite_slot_sync(dataplane_id)
    }

    /// Synchronous transient-failure increment shortcut when backed by local memory (`Drop`).
    pub fn try_record_transient_failure_sync(
        &self,
        dataplane_id: &str,
        max_retries: u32,
    ) -> Option<bool> {
        self.backend
            .try_record_transient_failure_sync(dataplane_id, max_retries)
    }

    /// Atomically claims the single-shot slot for `dataplane_id`.
    pub async fn reserve_finite_slot(&self, dataplane_id: &str) -> ReserveOutcome {
        self.backend.reserve_finite_slot(dataplane_id).await
    }

    /// Releases an in-flight `FINITE` slot on retryable abort; never reopens a `Done` slot.
    pub async fn release_finite_slot(&self, dataplane_id: &str) {
        self.backend.release_finite_slot(dataplane_id).await;
    }

    /// Permanently marks `dataplane_id` as `Done`; returns `true` for the single winning caller.
    pub async fn complete_finite_slot(&self, dataplane_id: &str) -> bool {
        self.backend.complete_finite_slot(dataplane_id).await
    }

    /// Clears consecutive transient failures after a `2xx` exchange.
    pub async fn record_success(&self, dataplane_id: &str) {
        self.backend.record_success(dataplane_id).await;
    }

    /// Records a transient upstream/sink failure and returns `true` once `max_retries` is exceeded.
    pub async fn record_transient_failure(&self, dataplane_id: &str, max_retries: u32) -> bool {
        self.backend
            .record_transient_failure(dataplane_id, max_retries)
            .await
    }
}
