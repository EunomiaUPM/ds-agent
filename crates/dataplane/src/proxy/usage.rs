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
//! a fallback to memory, so `count` becomes unknown and denies. Postgres keeps a snapshot (A5).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ymir_core::errors::{Errors, Outcome};

use crate::data::repo::agreement_uses::AgreementUsesRepoTrait;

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
    snapshot: Option<Arc<dyn AgreementUsesRepoTrait>>,
    /// Agreements this process already seeded from the snapshot.
    seeded: Mutex<HashSet<String>>,
    /// Agreements whose count moved since the last consolidation, with their limit.
    dirty: Mutex<HashMap<String, Option<u64>>>,
}

impl UsageCounter {
    pub fn with_redis(conn: redis::aio::MultiplexedConnection) -> Self {
        Self::new(Some(conn))
    }

    pub fn in_memory() -> Self {
        Self::new(None)
    }

    fn new(redis: Option<redis::aio::MultiplexedConnection>) -> Self {
        Self {
            redis,
            memory: Mutex::default(),
            snapshot: None,
            seeded: Mutex::default(),
            dirty: Mutex::default(),
        }
    }

    /// Seeds missing Redis keys from the snapshot and consolidates into it.
    pub fn with_snapshot(mut self, snapshot: Arc<dyn AgreementUsesRepoTrait>) -> Self {
        self.snapshot = Some(snapshot);
        self
    }

    /// Writes the moved counts to the snapshot; how many were saved.
    pub async fn consolidate(&self) -> usize {
        let moved: Vec<(String, Option<u64>)> = match self.dirty.lock() {
            Ok(mut dirty) => dirty.drain().collect(),
            Err(_) => return 0,
        };
        let mut saved = 0;
        for (agreement_id, limit) in moved {
            if self.save(&agreement_id, limit).await {
                saved += 1;
            }
        }
        saved
    }

    /// Writes one agreement's count now, as when it ends.
    pub async fn consolidate_one(&self, agreement_id: &str) {
        let limit = self
            .dirty
            .lock()
            .ok()
            .and_then(|mut dirty| dirty.remove(agreement_id))
            .flatten();
        self.save(agreement_id, limit).await;
    }

    async fn save(&self, agreement_id: &str, limit: Option<u64>) -> bool {
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        let result = match self.current(agreement_id).await {
            Ok(uses) => snapshot.save(agreement_id, uses, limit).await,
            Err(e) => Err(e),
        };
        if let Err(e) = &result {
            tracing::warn!(agreement = %agreement_id, error = %e, "uses not consolidated");
        }
        result.is_ok()
    }

    fn touched(&self, agreement_id: &str, limit: Option<u64>) {
        if self.snapshot.is_some() {
            if let Ok(mut dirty) = self.dirty.lock() {
                let entry = dirty.entry(agreement_id.to_string()).or_insert(limit);
                *entry = limit.or(*entry);
            }
        }
    }

    /// Once per process and agreement: a key Redis lost comes back from the snapshot.
    async fn seed(&self, agreement_id: &str) -> Outcome<()> {
        let (Some(snapshot), Some(mut conn)) = (&self.snapshot, self.redis.clone()) else {
            return Ok(());
        };
        if self
            .seeded
            .lock()
            .map(|seeded| seeded.contains(agreement_id))
            .unwrap_or(false)
        {
            return Ok(());
        }
        if let Some(uses) = snapshot.uses(agreement_id).await? {
            let _: Option<String> = redis::cmd("SET")
                .arg(Self::key(agreement_id))
                .arg(uses)
                .arg("NX")
                .query_async(&mut conn)
                .await
                .map_err(Self::failed)?;
        }
        if let Ok(mut seeded) = self.seeded.lock() {
            seeded.insert(agreement_id.to_string());
        }
        Ok(())
    }

    fn key(agreement_id: &str) -> String {
        format!("dp:agreement:uses:{agreement_id}")
    }

    fn failed(e: impl std::fmt::Display) -> Errors {
        Errors::crazy(format!("the usage counter failed: {e}"))
    }

    /// The uses so far.
    pub async fn current(&self, agreement_id: &str) -> Outcome<u64> {
        self.seed(agreement_id).await?;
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

    /// One more use if below `limit`, or always without one: the new count, or none when
    /// exhausted.
    pub async fn reserve(&self, agreement_id: &str, limit: Option<u64>) -> Outcome<Option<u64>> {
        self.seed(agreement_id).await?;
        self.touched(agreement_id, limit);
        let limit = limit.unwrap_or(i64::MAX as u64);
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
        self.touched(agreement_id, None);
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
