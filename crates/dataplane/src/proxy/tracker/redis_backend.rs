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

//! Redis Lua [`DeliveryTrackerBackendTrait`] adapter with local fallback on transient I/O errors.

use redis::AsyncCommands;

use crate::proxy::tracker::memory::InMemoryDeliveryTrackerBackend;
use crate::proxy::tracker::{DeliveryTrackerBackendTrait, ReserveOutcome};

pub struct RedisDeliveryTrackerBackend {
    conn: redis::aio::MultiplexedConnection,
    fallback: InMemoryDeliveryTrackerBackend,
}

impl RedisDeliveryTrackerBackend {
    const FINITE_SLOT_TTL_SECS: u64 = 86_400;
    const FAILURE_COUNTER_TTL_SECS: i64 = 3_600;

    pub fn new(conn: redis::aio::MultiplexedConnection) -> Self {
        Self {
            conn,
            fallback: InMemoryDeliveryTrackerBackend::new(),
        }
    }

    fn slot_key(dataplane_id: &str) -> String {
        format!("dp:finite:slot:{dataplane_id}")
    }

    fn fail_key(dataplane_id: &str) -> String {
        format!("dp:fail:count:{dataplane_id}")
    }
}

#[async_trait::async_trait]
impl DeliveryTrackerBackendTrait for RedisDeliveryTrackerBackend {
    async fn reserve_finite_slot(&self, dataplane_id: &str) -> ReserveOutcome {
        let mut conn = self.conn.clone();
        let key = Self::slot_key(dataplane_id);
        let res: redis::RedisResult<Option<String>> = redis::cmd("SET")
            .arg(&key)
            .arg("inflight")
            .arg("NX")
            .arg("EX")
            .arg(Self::FINITE_SLOT_TTL_SECS)
            .query_async(&mut conn)
            .await;
        match res {
            Ok(Some(_)) => ReserveOutcome::Reserved,
            Ok(None) => ReserveOutcome::Exhausted,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "redis reserve_finite_slot failed; falling back to local memory"
                );
                self.fallback.reserve_sync(dataplane_id)
            }
        }
    }

    async fn release_finite_slot(&self, dataplane_id: &str) {
        let mut conn = self.conn.clone();
        let key = Self::slot_key(dataplane_id);
        let script = redis::Script::new(
            r#"
            if redis.call('GET', KEYS[1]) == 'inflight' then
                return redis.call('DEL', KEYS[1])
            end
            return 0
            "#,
        );
        if script
            .key(&key)
            .invoke_async::<i32>(&mut conn)
            .await
            .is_ok()
        {
            return;
        }
        self.fallback.release_sync(dataplane_id);
    }

    async fn complete_finite_slot(&self, dataplane_id: &str) -> bool {
        let mut conn = self.conn.clone();
        let key = Self::slot_key(dataplane_id);
        let script = redis::Script::new(
            r#"
            if redis.call('GET', KEYS[1]) == 'done' then
                return 0
            end
            redis.call('SET', KEYS[1], 'done', 'EX', ARGV[1])
            return 1
            "#,
        );
        match script
            .key(&key)
            .arg(Self::FINITE_SLOT_TTL_SECS)
            .invoke_async::<i32>(&mut conn)
            .await
        {
            Ok(v) => v == 1,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "redis complete_finite_slot failed; falling back to local memory"
                );
                self.fallback.complete_sync(dataplane_id)
            }
        }
    }

    async fn record_success(&self, dataplane_id: &str) {
        let mut conn = self.conn.clone();
        let key = Self::fail_key(dataplane_id);
        let _: redis::RedisResult<()> = conn.del(&key).await;
        self.fallback.reset_failures_sync(dataplane_id);
    }

    async fn record_transient_failure(&self, dataplane_id: &str, max_retries: u32) -> bool {
        let mut conn = self.conn.clone();
        let key = Self::fail_key(dataplane_id);
        let script = redis::Script::new(
            r#"
            local n = redis.call('INCR', KEYS[1])
            if n == 1 then
                redis.call('EXPIRE', KEYS[1], ARGV[1])
            end
            return n
            "#,
        );
        match script
            .key(&key)
            .arg(Self::FAILURE_COUNTER_TTL_SECS)
            .invoke_async::<u64>(&mut conn)
            .await
        {
            Ok(count) => count > u64::from(max_retries),
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "redis record_transient_failure failed; falling back to local memory"
                );
                self.fallback.record_failure_sync(dataplane_id, max_retries)
            }
        }
    }
}
