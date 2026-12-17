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

//! Redis Lua [`LeaseBackendTrait`] adapter (`dataplane:kafka:lease:{dataplane_id}`).

use crate::relay::lease::{LeaseBackendTrait, LeaseRenewOutcome};

pub struct RedisLeaseBackend {
    conn: redis::aio::MultiplexedConnection,
}

impl RedisLeaseBackend {
    pub fn new(conn: redis::aio::MultiplexedConnection) -> Self {
        Self { conn }
    }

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
