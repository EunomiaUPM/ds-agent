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

//! Read-through L2 cache decorator over [`PolicyGroupStoreTrait`]; DB remains the source of truth.

use std::str::FromStr;
use std::sync::Arc;

use policy_api::entities::{
    CompiledPolicyGroup, NewCompiledPolicyGroup, PolicyGroupStatus, UseReservationOutcome,
};
use policy_api::services::group_store::PolicyGroupStoreTrait;
use urn::Urn;
use uuid::Uuid;
use ymir_cache::entity::EntityCacheTrait;
use ymir_core::errors::Outcome;

pub struct CachedPolicyGroupStore {
    inner: Arc<dyn PolicyGroupStoreTrait>,
    cache: Arc<dyn EntityCacheTrait<CompiledPolicyGroup>>,
}

impl CachedPolicyGroupStore {
    /// Wraps `inner` with `cache` as a non-authoritative read-through L2 layer.
    pub fn new(
        inner: Arc<dyn PolicyGroupStoreTrait>,
        cache: impl EntityCacheTrait<CompiledPolicyGroup> + 'static,
    ) -> Self {
        Self::shared(inner, Arc::new(cache))
    }

    /// Like [`new`](Self::new), with a cache already shared (as `CacheConfig::build` gives it).
    pub fn shared(
        inner: Arc<dyn PolicyGroupStoreTrait>,
        cache: Arc<dyn EntityCacheTrait<CompiledPolicyGroup>>,
    ) -> Self {
        Self { inner, cache }
    }

    /// Maps an arbitrary `group_id` deterministically into the URN key required by `EntityCacheTrait`.
    fn cache_key(group_id: &str) -> Urn {
        let digest = Uuid::new_v5(&Uuid::NAMESPACE_OID, group_id.as_bytes());
        Urn::from_str(&format!("urn:policy-group:{digest}"))
            .expect("deterministic UUIDv5 URN is valid")
    }

    /// Best-effort cache eviction; primary DB writes never fail if L2 is unreachable.
    async fn evict(&self, group_id: &str) {
        let key = Self::cache_key(group_id);
        if let Err(err) = self.cache.delete_single(&key).await {
            tracing::warn!(group_id, error = %err, "L2 policy group cache eviction failed");
        }
    }

    async fn store_in_cache(&self, group: &CompiledPolicyGroup) {
        let key = Self::cache_key(&group.group_id);
        if let Err(err) = self.cache.set_single(&key, group).await {
            tracing::warn!(group_id = %group.group_id, error = %err, "L2 policy group cache write failed");
        }
    }
}

#[async_trait::async_trait]
impl PolicyGroupStoreTrait for CachedPolicyGroupStore {
    async fn put_group(&self, group: &NewCompiledPolicyGroup) -> Outcome<CompiledPolicyGroup> {
        let stored = self.inner.put_group(group).await?;
        self.store_in_cache(&stored).await;
        Ok(stored)
    }

    async fn get_group(&self, group_id: &str) -> Outcome<Option<CompiledPolicyGroup>> {
        let key = Self::cache_key(group_id);
        match self.cache.get_single(&key).await {
            Ok(Some(cached)) => return Ok(Some(cached)),
            Ok(None) => {}
            Err(err) => {
                tracing::warn!(group_id, error = %err, "L2 policy group cache read failed; falling back to primary store");
            }
        }
        let fetched = self.inner.get_group(group_id).await?;
        if let Some(group) = &fetched {
            self.store_in_cache(group).await;
        }
        Ok(fetched)
    }

    async fn set_group_status(&self, group_id: &str, status: PolicyGroupStatus) -> Outcome<()> {
        self.inner.set_group_status(group_id, status).await?;
        self.evict(group_id).await;
        Ok(())
    }

    async fn delete_group(&self, group_id: &str) -> Outcome<()> {
        self.inner.delete_group(group_id).await?;
        self.evict(group_id).await;
        Ok(())
    }

    async fn reserve_use(
        &self,
        group_id: &str,
        limit: Option<u64>,
    ) -> Outcome<UseReservationOutcome> {
        let outcome = self.inner.reserve_use(group_id, limit).await?;
        // Live `uses` always execute against Postgres; evict L2 only when `status` flips to `FULFILLED`.
        if matches!(
            outcome,
            UseReservationOutcome::Reserved {
                fulfilled: true,
                ..
            }
        ) {
            self.evict(group_id).await;
        }
        Ok(outcome)
    }

    async fn refund_use(&self, group_id: &str) -> Outcome<()> {
        self.inner.refund_use(group_id).await?;
        self.evict(group_id).await;
        Ok(())
    }
}
