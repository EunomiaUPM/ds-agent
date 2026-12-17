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

//! Per-transfer distributed lease ensuring exclusive single-worker Kafka ownership across replicas.

pub mod memory;
pub mod redis_backend;
pub mod sea_orm_backend;

use std::sync::Arc;
use std::time::Duration;

use sea_orm::DatabaseConnection;
use uuid::Uuid;

use crate::relay::lease::memory::MemoryLeaseBackend;
use crate::relay::lease::redis_backend::RedisLeaseBackend;
use crate::relay::lease::sea_orm_backend::SeaOrmLeaseBackend;

/// Default lease TTL in milliseconds (`45 s`), renewed every `10 s`.
pub const DEFAULT_KAFKA_LEASE_TTL_MS: u64 = 45_000;
/// Default renewal cadence in milliseconds (`10 s`).
pub const DEFAULT_KAFKA_LEASE_RENEW_MS: u64 = 10_000;

/// Result of attempting to extend an active distributed lease.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaseRenewOutcome {
    /// Lease TTL was extended by the current owner token.
    Renewed,
    /// Lease expired or was acquired by another owner token.
    LostOwnership,
    /// Lease storage backend experienced a transient I/O failure.
    BackendError,
}

/// Pluggable storage backend for distributed or in-memory transfer leases.
#[mockall::automock]
#[async_trait::async_trait]
pub trait LeaseBackendTrait: Send + Sync + 'static {
    /// Claims `dataplane_id` for `owner_token` if free, expired, or already owned by `owner_token`.
    async fn acquire(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> bool;
    /// Extends the lease TTL only if `owner_token` still holds an unexpired lease.
    async fn renew(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> LeaseRenewOutcome;
    /// Releases the lease only if `owner_token` is still the active owner.
    async fn release(&self, dataplane_id: &str, owner_token: &str);
}

/// Coordinates exclusive per-transfer ownership across dataplane replicas.
pub struct KafkaLeaseManager {
    replica_id: String,
    ttl_ms: u64,
    backend: Arc<dyn LeaseBackendTrait>,
}

impl Default for KafkaLeaseManager {
    fn default() -> Self {
        Self::in_memory()
    }
}

impl KafkaLeaseManager {
    /// Pure in-memory lease manager for unit tests without external infrastructure.
    pub fn in_memory() -> Self {
        Self::with_backend(Arc::new(MemoryLeaseBackend::new()))
    }

    /// PostgreSQL-backed lease manager safe across horizontally scaled replicas without Redis.
    pub fn with_postgres(db: DatabaseConnection) -> Self {
        Self::with_backend(Arc::new(SeaOrmLeaseBackend::new(db)))
    }

    /// Redis-backed lease manager safe across horizontally scaled dataplane replicas.
    pub fn with_redis(conn: redis::aio::MultiplexedConnection) -> Self {
        Self::with_backend(Arc::new(RedisLeaseBackend::new(conn)))
    }

    /// Lease manager backed by a custom [`LeaseBackendTrait`] implementation.
    pub fn with_backend(backend: Arc<dyn LeaseBackendTrait>) -> Self {
        Self {
            replica_id: Uuid::new_v4().to_string(),
            ttl_ms: DEFAULT_KAFKA_LEASE_TTL_MS,
            backend,
        }
    }

    /// Overrides the replica identifier for deterministic multi-replica tests.
    pub fn with_replica_id(mut self, replica_id: impl Into<String>) -> Self {
        self.replica_id = replica_id.into();
        self
    }

    /// Overrides the lease TTL in milliseconds (floored at `60 ms`).
    pub fn with_ttl_ms(mut self, ttl_ms: u64) -> Self {
        self.ttl_ms = ttl_ms.max(60);
        self
    }

    /// Unique identifier of this dataplane replica.
    pub fn replica_id(&self) -> &str {
        &self.replica_id
    }

    /// Mints a unique per-worker ownership token (`{replica_id}:{uuid}`).
    pub fn mint_owner_token(&self) -> String {
        format!("{}:{}", self.replica_id, Uuid::new_v4())
    }

    /// Heartbeat cadence (`10 s` at the default `45 s` TTL, scaled proportionally for custom TTLs).
    pub fn renew_interval(&self) -> Duration {
        if self.ttl_ms == DEFAULT_KAFKA_LEASE_TTL_MS {
            Duration::from_millis(DEFAULT_KAFKA_LEASE_RENEW_MS)
        } else {
            Duration::from_millis((self.ttl_ms * 2 / 9).max(20))
        }
    }

    /// Acquires the lease using `owner_token`; fails closed (`false`) if held or if backend fails.
    pub async fn acquire_for(&self, dataplane_id: &str, owner_token: &str) -> bool {
        self.backend
            .acquire(dataplane_id, owner_token, self.ttl_ms)
            .await
    }

    /// Extends the lease TTL if `owner_token` is still the active owner.
    pub async fn renew_for(&self, dataplane_id: &str, owner_token: &str) -> LeaseRenewOutcome {
        self.backend
            .renew(dataplane_id, owner_token, self.ttl_ms)
            .await
    }

    /// Releases the lease if and only if `owner_token` is still the active owner.
    pub async fn release_for(&self, dataplane_id: &str, owner_token: &str) {
        self.backend.release(dataplane_id, owner_token).await;
    }

    /// Acquires the lease using the replica identifier directly.
    pub async fn acquire(&self, dataplane_id: &str) -> bool {
        self.acquire_for(dataplane_id, &self.replica_id).await
    }

    /// Renews the lease using the replica identifier directly.
    pub async fn renew(&self, dataplane_id: &str) -> bool {
        self.renew_for(dataplane_id, &self.replica_id).await == LeaseRenewOutcome::Renewed
    }

    /// Releases the lease using the replica identifier directly.
    pub async fn release(&self, dataplane_id: &str) {
        self.release_for(dataplane_id, &self.replica_id).await;
    }
}
