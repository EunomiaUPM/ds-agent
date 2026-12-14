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

//! The uses of each agreement, shared by every replica: reserve before serving, refund when the
//! origin fails. With Redis a Lua script makes the reservation atomic; a failure is an error, never
//! a fallback to memory, so `count` becomes unknown and denies.

use std::collections::HashMap;
use std::sync::Mutex;

use ymir_core::errors::{Errors, Outcome};

/// Reserves one use only while the count is below the limit; `-1` when exhausted.
const RESERVE_SCRIPT: &str = r"
local n = tonumber(redis.call('GET', KEYS[1]) or '0')
if n >= tonumber(ARGV[1]) then return -1 end
return redis.call('INCR', KEYS[1])
";

/// Gives a use back, never below zero.
const REFUND_SCRIPT: &str = r"
local n = tonumber(redis.call('GET', KEYS[1]) or '0')
if n <= 0 then return 0 end
return redis.call('DECR', KEYS[1])
";

pub struct UsageCounter {
    redis: Option<redis::aio::MultiplexedConnection>,
    /// Only without Redis: a single process, as in tests.
    memory: Mutex<HashMap<String, u64>>,
}

impl UsageCounter {
    pub fn with_redis(conn: redis::aio::MultiplexedConnection) -> Self {
        Self {
            redis: Some(conn),
            memory: Mutex::default(),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            redis: None,
            memory: Mutex::default(),
        }
    }

    fn key(agreement_id: &str) -> String {
        format!("dp:agreement:uses:{agreement_id}")
    }

    fn failed(e: impl std::fmt::Display) -> Errors {
        Errors::crazy(format!("the usage counter failed: {e}"))
    }

    /// The uses so far.
    pub async fn current(&self, agreement_id: &str) -> Outcome<u64> {
        let key = Self::key(agreement_id);
        if let Some(mut conn) = self.redis.clone() {
            let n: Option<u64> = redis::cmd("GET")
                .arg(&key)
                .query_async(&mut conn)
                .await
                .map_err(Self::failed)?;
            return Ok(n.unwrap_or(0));
        }
        let memory = self.memory.lock().map_err(Self::failed)?;
        Ok(memory.get(&key).copied().unwrap_or(0))
    }

    /// One more use if below `limit`: the new count, or none when exhausted.
    pub async fn reserve(&self, agreement_id: &str, limit: u64) -> Outcome<Option<u64>> {
        let key = Self::key(agreement_id);
        if let Some(mut conn) = self.redis.clone() {
            let n: i64 = redis::Script::new(RESERVE_SCRIPT)
                .key(&key)
                .arg(limit)
                .invoke_async(&mut conn)
                .await
                .map_err(Self::failed)?;
            return Ok(u64::try_from(n).ok());
        }
        let mut memory = self.memory.lock().map_err(Self::failed)?;
        let n = memory.entry(key).or_insert(0);
        if *n >= limit {
            return Ok(None);
        }
        *n += 1;
        Ok(Some(*n))
    }

    /// Gives back a use that was not served.
    pub async fn refund(&self, agreement_id: &str) -> Outcome<()> {
        let key = Self::key(agreement_id);
        if let Some(mut conn) = self.redis.clone() {
            let _: i64 = redis::Script::new(REFUND_SCRIPT)
                .key(&key)
                .invoke_async(&mut conn)
                .await
                .map_err(Self::failed)?;
            return Ok(());
        }
        let mut memory = self.memory.lock().map_err(Self::failed)?;
        if let Some(n) = memory.get_mut(&key) {
            *n = n.saturating_sub(1);
        }
        Ok(())
    }
}
