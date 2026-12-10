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

//! Per-transfer distributed lease (`dataplane:kafka:lease:{dataplane_id}`) ensuring exclusive
//! single-worker ownership across replicas without falling back to local memory on Redis errors.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use uuid::Uuid;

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
    /// Lease backend (Redis) experienced a transient I/O failure.
    BackendError,
}

/// Pluggable storage backend for distributed or in-memory transfer leases.
#[async_trait::async_trait]
pub trait LeaseBackendTrait: Send + Sync + 'static {
    async fn acquire(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> bool;
    async fn renew(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> LeaseRenewOutcome;
    async fn release(&self, dataplane_id: &str, owner_token: &str);
}

struct MemoryLease {
    owner: String,
    expires_at: Instant,
}

#[derive(Default)]
struct MemoryLeaseBackend {
    entries: Mutex<HashMap<String, MemoryLease>>,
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

struct RedisLeaseBackend {
    conn: redis::aio::MultiplexedConnection,
}

impl RedisLeaseBackend {
    fn lease_key(dataplane_id: &str) -> String {
        format!("dataplane:kafka:lease:{dataplane_id}")
    }
}

#[async_trait::async_trait]
impl LeaseBackendTrait for RedisLeaseBackend {
    async fn acquire(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> bool {
        let mut conn = self.conn.clone();
        let key = Self::lease_key(dataplane_id);
        let script = redis::Script::new(
            r#"
            local cur = redis.call('GET', KEYS[1])
            if (not cur) or (cur == ARGV[1]) then
                redis.call('SET', KEYS[1], ARGV[1], 'PX', ARGV[2])
                return 1
            end
            return 0
            "#,
        );
        match script
            .key(&key)
            .arg(owner_token)
            .arg(ttl_ms)
            .invoke_async::<i32>(&mut conn)
            .await
        {
            Ok(v) => v == 1,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "redis kafka lease acquire failed; failing closed to prevent split-brain"
                );
                false
            }
        }
    }

    async fn renew(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> LeaseRenewOutcome {
        let mut conn = self.conn.clone();
        let key = Self::lease_key(dataplane_id);
        let script = redis::Script::new(
            r#"
            if redis.call('GET', KEYS[1]) == ARGV[1] then
                return redis.call('PEXPIRE', KEYS[1], ARGV[2])
            end
            return 0
            "#,
        );
        match script
            .key(&key)
            .arg(owner_token)
            .arg(ttl_ms)
            .invoke_async::<i32>(&mut conn)
            .await
        {
            Ok(1) => LeaseRenewOutcome::Renewed,
            Ok(_) => LeaseRenewOutcome::LostOwnership,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "redis kafka lease renew failed"
                );
                LeaseRenewOutcome::BackendError
            }
        }
    }

    async fn release(&self, dataplane_id: &str, owner_token: &str) {
        let mut conn = self.conn.clone();
        let key = Self::lease_key(dataplane_id);
        let script = redis::Script::new(
            r#"
            if redis.call('GET', KEYS[1]) == ARGV[1] then
                return redis.call('DEL', KEYS[1])
            end
            return 0
            "#,
        );
        if let Err(e) = script
            .key(&key)
            .arg(owner_token)
            .invoke_async::<i32>(&mut conn)
            .await
        {
            tracing::warn!(
                error = %e,
                dataplane_id,
                "redis kafka lease release failed"
            );
        }
    }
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
    /// Pure in-memory lease manager for unit tests without Redis.
    pub fn in_memory() -> Self {
        Self::with_backend(Arc::new(MemoryLeaseBackend::default()))
    }

    /// Redis-backed lease manager safe across horizontally scaled dataplane replicas.
    pub fn with_redis(conn: redis::aio::MultiplexedConnection) -> Self {
        Self::with_backend(Arc::new(RedisLeaseBackend { conn }))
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

    /// Mints a unique per-worker ownership token (`{replica_id}:{uuid}`) so a cancelled worker
    /// cannot release a lease acquired by its successor on the same replica.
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

    /// Acquires the lease using `owner_token`; fails closed (`false`) if held or if Redis fails.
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
