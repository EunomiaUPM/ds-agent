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

//! Idempotent flows: atomic claim, rollback release, and Postgres-backed multi-replica storage.

use std::collections::HashMap;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, FixedOffset, Utc};
use sea_orm::{ConnectionTrait, DatabaseBackend, QueryResult, Statement};
use serde::de::DeserializeOwned;
use serde::Serialize;
use ymir_core::errors::{Errors, Outcome};
use ymir_data::repo::sea_orm::Executor;

use crate::errors::ConflictErrors;
use crate::flow::{FlowCx, FlowError, FlowGuardTrait, FlowTrait, GuardVerdict, RollbackFuture};
use crate::validation::{codes, violation};

ymir_core::str_id!(IdempotencyKey, String);

/// What the store knows about a key it has seen before.
#[derive(Debug, Clone)]
pub struct IdempotencyRecord {
    pub key: IdempotencyKey,
    /// The canonical hash of the message that first claimed this key.
    pub canonical_hash: [u8; 32],
    pub first_seen_at: DateTime<Utc>,
    /// Process version when the key was claimed; `None` when the message creates the process.
    pub process_version_at_claim: Option<u64>,
    /// Process version the message left behind, what a retry must still find; `None` in flight.
    pub process_version_after: Option<u64>,
    /// The first answer, replayed on a retry; `None` while the first message is in flight.
    pub response: Option<serde_json::Value>,
}

impl IdempotencyRecord {
    /// Whether `current` shows the process moved on since, by something other than this message.
    pub fn superseded_by(&self, current: Option<u64>) -> bool {
        match (
            self.process_version_after.or(self.process_version_at_claim),
            current,
        ) {
            (Some(expected), Some(current)) => current > expected,
            _ => false,
        }
    }

    fn conflict_reason(&self) -> String {
        format!(
            "idempotency key {} was first used at {} for a message with different content",
            self.key, self.first_seen_at
        )
    }
}

/// Outcome of atomically attempting to claim an idempotency key.
#[derive(Debug, Clone)]
pub enum ClaimOutcome {
    /// This caller won the claim (brand-new or superseding an older process version).
    Claimed(IdempotencyRecord),
    /// Another active or completed record already owns this key at the current version.
    Existing(IdempotencyRecord),
}

/// The outcome of checking a message against the store.
#[derive(Debug)]
pub enum IdempotencyVerdict {
    /// First time this key is seen: execute.
    New(IdempotencyKey),
    /// Same message again: replay the stored answer (`None` while still in flight).
    Replay(Box<IdempotencyRecord>),
    /// Same key, different content: the peer reused an identity, not a retry.
    Conflict(Box<IdempotencyRecord>),
    /// Same message, but the process moved on since: a new transition, such as a restart.
    Superseded {
        key: IdempotencyKey,
        previous: Box<IdempotencyRecord>,
    },
}

/// Storage of idempotency records.
#[mockall::automock]
#[async_trait::async_trait]
pub trait IdempotencyStoreTrait: Send + Sync {
    async fn get_idempotency_record(
        &self,
        key: &IdempotencyKey,
    ) -> Outcome<Option<IdempotencyRecord>>;

    /// Stores the record, replacing any earlier one with the same key.
    async fn put_idempotency_record(&self, record: IdempotencyRecord) -> Outcome<()>;

    /// Releases a claimed key after a failed or rolled-back flow transition.
    async fn remove_idempotency_record(&self, key: &IdempotencyKey) -> Outcome<()>;

    /// Atomically claims `key` when absent or superseded, returning `Existing` otherwise.
    async fn try_claim_idempotency_record(
        &self,
        key: IdempotencyKey,
        canonical_hash: [u8; 32],
        process_version: Option<u64>,
    ) -> Outcome<ClaimOutcome>;
}

/// In-memory store for isolated unit tests without Postgres.
#[derive(Debug, Default)]
pub struct InMemoryIdempotencyStore {
    records: Mutex<HashMap<String, IdempotencyRecord>>,
}

impl InMemoryIdempotencyStore {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> Outcome<std::sync::MutexGuard<'_, HashMap<String, IdempotencyRecord>>> {
        self.records
            .lock()
            .map_err(|_| Errors::crazy("idempotency store mutex is poisoned"))
    }
}

#[async_trait::async_trait]
impl IdempotencyStoreTrait for InMemoryIdempotencyStore {
    async fn get_idempotency_record(
        &self,
        key: &IdempotencyKey,
    ) -> Outcome<Option<IdempotencyRecord>> {
        Ok(self.lock()?.get(key.as_str()).cloned())
    }

    async fn put_idempotency_record(&self, record: IdempotencyRecord) -> Outcome<()> {
        self.lock()?.insert(record.key.as_str().to_string(), record);
        Ok(())
    }

    async fn remove_idempotency_record(&self, key: &IdempotencyKey) -> Outcome<()> {
        self.lock()?.remove(key.as_str());
        Ok(())
    }

    async fn try_claim_idempotency_record(
        &self,
        key: IdempotencyKey,
        canonical_hash: [u8; 32],
        process_version: Option<u64>,
    ) -> Outcome<ClaimOutcome> {
        let mut guard = self.lock()?;
        if let Some(existing) = guard.get(key.as_str()) {
            if !existing.superseded_by(process_version) {
                return Ok(ClaimOutcome::Existing(existing.clone()));
            }
        }
        let claimed = IdempotencyRecord {
            key: key.clone(),
            canonical_hash,
            first_seen_at: Utc::now(),
            process_version_at_claim: process_version,
            process_version_after: None,
            response: None,
        };
        guard.insert(key.as_str().to_string(), claimed.clone());
        Ok(ClaimOutcome::Claimed(claimed))
    }
}

/// Durable Postgres idempotency store over `dsp_idempotency_records` with 24 h TTL cleanup.
/// A claim without an answer only holds its key for a short lease, so a crash does not block retries.
pub struct PostgresIdempotencyStore {
    db: Executor,
    agent: String,
    ttl: Duration,
    claim_lease: Duration,
    last_purge_epoch: AtomicI64,
}

impl PostgresIdempotencyStore {
    /// Default retention window (24 hours) and minimum interval between opportunistic TTL sweeps.
    pub const DEFAULT_TTL: Duration = Duration::from_secs(24 * 60 * 60);
    /// How long an unanswered claim blocks retries before another caller may take it over.
    pub const DEFAULT_CLAIM_LEASE: Duration = Duration::from_secs(60);
    const PURGE_INTERVAL_SECS: i64 = 300;

    /// Creates a store scoped to `agent` (e.g. `"transfer"` or `"negotiation"`).
    pub fn new(db: impl Into<Executor>, agent: impl Into<String>) -> Self {
        Self {
            db: db.into(),
            agent: agent.into(),
            ttl: Self::DEFAULT_TTL,
            claim_lease: Self::DEFAULT_CLAIM_LEASE,
            last_purge_epoch: AtomicI64::new(0),
        }
    }

    /// Overrides the record retention TTL (for deterministic expiry tests).
    pub fn with_ttl(mut self, ttl: Duration) -> Self {
        self.ttl = ttl;
        self
    }

    /// Overrides the lease of unanswered claims (for deterministic takeover tests).
    pub fn with_claim_lease(mut self, lease: Duration) -> Self {
        self.claim_lease = lease;
        self
    }

    /// Deletes all expired rows for this agent and returns how many were removed.
    pub async fn purge_expired(&self) -> Outcome<u64> {
        let now: DateTime<FixedOffset> = Utc::now().fixed_offset();
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "DELETE FROM dsp_idempotency_records WHERE agent = $1 AND expires_at <= $2",
            [self.agent.clone().into(), now.into()],
        );
        let res = self.db.execute(stmt).await.map_err(|e| {
            Errors::db("failed to purge expired idempotency records").with_source(e)
        })?;
        Ok(res.rows_affected())
    }

    async fn maybe_purge_expired(&self, now_epoch: i64) {
        let prev = self.last_purge_epoch.load(Ordering::Relaxed);
        if now_epoch - prev < Self::PURGE_INTERVAL_SECS {
            return;
        }
        if self
            .last_purge_epoch
            .compare_exchange(prev, now_epoch, Ordering::AcqRel, Ordering::Relaxed)
            .is_ok()
        {
            let _ = self.purge_expired().await;
        }
    }

    fn decode_row(key: &IdempotencyKey, row: QueryResult) -> Outcome<IdempotencyRecord> {
        let hash_vec: Vec<u8> = row
            .try_get("", "canonical_hash")
            .map_err(|e| Errors::db("invalid canonical_hash column").with_source(e))?;
        let canonical_hash: [u8; 32] = hash_vec
            .try_into()
            .map_err(|_| Errors::db("stored canonical_hash is not 32 bytes"))?;
        let first_seen: DateTime<FixedOffset> = row
            .try_get("", "first_seen_at")
            .map_err(|e| Errors::db("invalid first_seen_at column").with_source(e))?;
        let version_at_claim: Option<i64> = row
            .try_get("", "process_version_at_claim")
            .map_err(|e| Errors::db("invalid process_version_at_claim column").with_source(e))?;
        let version_after: Option<i64> = row
            .try_get("", "process_version_after")
            .map_err(|e| Errors::db("invalid process_version_after column").with_source(e))?;
        let response: Option<serde_json::Value> = row
            .try_get("", "response")
            .map_err(|e| Errors::db("invalid response column").with_source(e))?;

        Ok(IdempotencyRecord {
            key: key.clone(),
            canonical_hash,
            first_seen_at: first_seen.with_timezone(&Utc),
            process_version_at_claim: version_at_claim.and_then(|v| u64::try_from(v).ok()),
            process_version_after: version_after.and_then(|v| u64::try_from(v).ok()),
            response,
        })
    }

    fn claim_lease_chrono(&self) -> chrono::Duration {
        chrono::Duration::from_std(self.claim_lease)
            .unwrap_or_else(|_| chrono::Duration::seconds(60))
    }

    fn ttl_chrono(&self) -> chrono::Duration {
        chrono::Duration::from_std(self.ttl).unwrap_or_else(|_| chrono::Duration::hours(24))
    }
}

#[async_trait::async_trait]
impl IdempotencyStoreTrait for PostgresIdempotencyStore {
    async fn get_idempotency_record(
        &self,
        key: &IdempotencyKey,
    ) -> Outcome<Option<IdempotencyRecord>> {
        let now = Utc::now().fixed_offset();
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "SELECT canonical_hash, first_seen_at, process_version_at_claim, \
                    process_version_after, response \
             FROM dsp_idempotency_records \
             WHERE agent = $1 AND key = $2 AND expires_at > $3",
            [
                self.agent.clone().into(),
                key.as_str().to_string().into(),
                now.into(),
            ],
        );
        let row = self
            .db
            .query_one(stmt)
            .await
            .map_err(|e| Errors::db("failed to query idempotency record").with_source(e))?;
        row.map(|r| Self::decode_row(key, r)).transpose()
    }

    async fn put_idempotency_record(&self, record: IdempotencyRecord) -> Outcome<()> {
        // Unanswered claims get the short lease; an answer keeps the key for the full TTL.
        let window = match record.response {
            Some(_) => self.ttl_chrono(),
            None => self.claim_lease_chrono(),
        };
        let expires_at = (Utc::now() + window).fixed_offset();
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "INSERT INTO dsp_idempotency_records ( \
                 agent, key, canonical_hash, first_seen_at, \
                 process_version_at_claim, process_version_after, response, expires_at \
             ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (agent, key) DO UPDATE SET \
                 canonical_hash = EXCLUDED.canonical_hash, \
                 first_seen_at = EXCLUDED.first_seen_at, \
                 process_version_at_claim = EXCLUDED.process_version_at_claim, \
                 process_version_after = EXCLUDED.process_version_after, \
                 response = EXCLUDED.response, \
                 expires_at = EXCLUDED.expires_at",
            [
                self.agent.clone().into(),
                record.key.as_str().to_string().into(),
                record.canonical_hash.to_vec().into(),
                record.first_seen_at.fixed_offset().into(),
                record.process_version_at_claim.map(|v| v as i64).into(),
                record.process_version_after.map(|v| v as i64).into(),
                record.response.into(),
                expires_at.into(),
            ],
        );
        self.db
            .execute(stmt)
            .await
            .map_err(|e| Errors::db("failed to store idempotency record").with_source(e))?;
        Ok(())
    }

    async fn remove_idempotency_record(&self, key: &IdempotencyKey) -> Outcome<()> {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "DELETE FROM dsp_idempotency_records WHERE agent = $1 AND key = $2 AND response IS NULL",
            [
                self.agent.clone().into(),
                key.as_str().to_string().into(),
            ],
        );
        self.db
            .execute(stmt)
            .await
            .map_err(|e| Errors::db("failed to remove idempotency record").with_source(e))?;
        Ok(())
    }

    async fn try_claim_idempotency_record(
        &self,
        key: IdempotencyKey,
        canonical_hash: [u8; 32],
        process_version: Option<u64>,
    ) -> Outcome<ClaimOutcome> {
        let now_utc = Utc::now();
        self.maybe_purge_expired(now_utc.timestamp()).await;
        let now = now_utc.fixed_offset();
        // The full TTL starts when the answer is stored (`put_idempotency_record`).
        let expires_at = (now_utc + self.claim_lease_chrono()).fixed_offset();
        let version_i64 = process_version.map(|v| v as i64);

        for _ in 0..2 {
            let stmt = Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                "INSERT INTO dsp_idempotency_records ( \
                     agent, key, canonical_hash, first_seen_at, \
                     process_version_at_claim, process_version_after, response, expires_at \
                 ) VALUES ($1, $2, $3, $4, $5, NULL, NULL, $6) \
                 ON CONFLICT (agent, key) DO UPDATE SET \
                     canonical_hash = EXCLUDED.canonical_hash, \
                     first_seen_at = EXCLUDED.first_seen_at, \
                     process_version_at_claim = EXCLUDED.process_version_at_claim, \
                     process_version_after = NULL, \
                     response = NULL, \
                     expires_at = EXCLUDED.expires_at \
                 WHERE dsp_idempotency_records.expires_at <= $4 \
                    OR ( \
                        $5::BIGINT IS NOT NULL \
                        AND COALESCE( \
                            dsp_idempotency_records.process_version_after, \
                            dsp_idempotency_records.process_version_at_claim \
                        ) IS NOT NULL \
                        AND $5::BIGINT > COALESCE( \
                            dsp_idempotency_records.process_version_after, \
                            dsp_idempotency_records.process_version_at_claim \
                        ) \
                    )",
                [
                    self.agent.clone().into(),
                    key.as_str().to_string().into(),
                    canonical_hash.to_vec().into(),
                    now.into(),
                    version_i64.into(),
                    expires_at.into(),
                ],
            );
            let res = self
                .db
                .execute(stmt)
                .await
                .map_err(|e| Errors::db("failed to claim idempotency key").with_source(e))?;
            if res.rows_affected() > 0 {
                return Ok(ClaimOutcome::Claimed(IdempotencyRecord {
                    key,
                    canonical_hash,
                    first_seen_at: now_utc,
                    process_version_at_claim: process_version,
                    process_version_after: None,
                    response: None,
                }));
            }
            if let Some(existing) = self.get_idempotency_record(&key).await? {
                return Ok(ClaimOutcome::Existing(existing));
            }
        }

        Err(Errors::conflict("concurrent idempotency claim race"))
    }
}

/// What a flow's facts say about the message they were loaded for.
pub trait IdempotentFactsTrait {
    fn idempotency_key(&self) -> &IdempotencyKey;
    fn canonical_hash(&self) -> &[u8; 32];
    /// The process version now, or `None` when the message creates the process.
    fn process_version(&self) -> Option<u64>;
}

/// What a flow's output says about the message it answered.
pub trait IdempotentOutputTrait {
    fn idempotency_key(&self) -> &IdempotencyKey;
    /// The process version the message left behind.
    fn process_version(&self) -> Option<u64>;
}

/// Atomic idempotency guard: claims before applying, releases on rollback, and records answer after commit.
#[derive(Clone)]
pub struct IdempotencyGuard {
    store: Arc<dyn IdempotencyStoreTrait>,
}

impl IdempotencyGuard {
    pub fn new(store: Arc<dyn IdempotencyStoreTrait>) -> Self {
        Self { store }
    }

    /// Classifies a message; the version tells a retry from a restart carrying the same pids.
    pub async fn check(
        &self,
        key: &IdempotencyKey,
        canonical_hash: &[u8; 32],
        process_version: Option<u64>,
    ) -> Outcome<IdempotencyVerdict> {
        let Some(record) = self.store.get_idempotency_record(key).await? else {
            return Ok(IdempotencyVerdict::New(key.clone()));
        };
        if record.superseded_by(process_version) {
            return Ok(IdempotencyVerdict::Superseded {
                key: key.clone(),
                previous: Box::new(record),
            });
        }
        if &record.canonical_hash != canonical_hash {
            return Ok(IdempotencyVerdict::Conflict(Box::new(record)));
        }
        Ok(IdempotencyVerdict::Replay(Box::new(record)))
    }

    /// Claims the key for a message about to run; overwrites a superseded record.
    pub async fn claim(
        &self,
        key: IdempotencyKey,
        canonical_hash: [u8; 32],
        process_version: Option<u64>,
    ) -> Outcome<IdempotencyRecord> {
        let record = IdempotencyRecord {
            key,
            canonical_hash,
            first_seen_at: Utc::now(),
            process_version_at_claim: process_version,
            process_version_after: None,
            response: None,
        };
        self.store.put_idempotency_record(record.clone()).await?;
        Ok(record)
    }

    /// Releases an in-flight claim when a flow aborts before committing.
    pub async fn release(&self, key: &IdempotencyKey) -> Outcome<()> {
        self.store.remove_idempotency_record(key).await
    }

    /// Attaches the answer and the version it left, so a retry can be replayed.
    pub async fn record_response(
        &self,
        key: &IdempotencyKey,
        response: serde_json::Value,
        process_version_after: Option<u64>,
    ) -> Outcome<()> {
        let Some(mut record) = self.store.get_idempotency_record(key).await? else {
            return Ok(());
        };
        record.response = Some(response);
        record.process_version_after = process_version_after;
        self.store.put_idempotency_record(record).await
    }

    fn conflict(reason: impl Into<String>) -> FlowError {
        FlowError::Conflict(violation("@type", codes::STALE, reason.into()))
    }
}

#[async_trait::async_trait]
impl<F> FlowGuardTrait<F> for IdempotencyGuard
where
    F: FlowTrait,
    F::Facts: IdempotentFactsTrait,
    F::Output: IdempotentOutputTrait + Serialize + DeserializeOwned,
{
    async fn after_load(
        &self,
        _cx: &FlowCx<'_, F::Caller>,
        _key: &F::Key,
        facts: &F::Facts,
    ) -> Result<GuardVerdict<F::Output>, FlowError> {
        let version = facts.process_version();
        let hash = *facts.canonical_hash();
        match self
            .store
            .try_claim_idempotency_record(facts.idempotency_key().clone(), hash, version)
            .await?
        {
            ClaimOutcome::Claimed(_) => Ok(GuardVerdict::Continue),
            ClaimOutcome::Existing(record) => {
                if record.canonical_hash != hash {
                    return Err(Self::conflict(record.conflict_reason()));
                }
                match record.response {
                    Some(response) => serde_json::from_value(response)
                        .map(GuardVerdict::Replay)
                        .map_err(|e| Self::conflict(format!("stored reply is unreadable: {e}"))),
                    None => Err(Self::conflict("the same message is still being processed")),
                }
            }
        }
    }

    async fn after_commit(
        &self,
        _caller: &F::Caller,
        _key: &F::Key,
        output: &F::Output,
    ) -> Outcome<()> {
        let response = serde_json::to_value(output).unwrap_or_default();
        self.record_response(output.idempotency_key(), response, output.process_version())
            .await
    }

    fn after_rollback(
        &self,
        _caller: &F::Caller,
        _key: &F::Key,
        facts: &F::Facts,
    ) -> Option<RollbackFuture> {
        let store = self.store.clone();
        let key = facts.idempotency_key().clone();
        Some(Box::pin(async move {
            store.remove_idempotency_record(&key).await
        }))
    }
}
