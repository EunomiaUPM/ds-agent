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

//! Optional L2 `read-through` cache over [`PolicyGroupStoreTrait`], on ymir-cache's entity caches.

pub mod cached_store;

use std::sync::Arc;

use policy_api::entities::CompiledPolicyGroup;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use ymir_cache::entity::{CacheBackend, CacheConfig, CacheSecrets};
use ymir_core::errors::Outcome;

pub use cached_store::CachedPolicyGroupStore;

/// Wires an optional L2 cache in front of a primary [`PolicyGroupStoreTrait`] per [`CacheBackend`].
pub struct PolicyGroupCacheBuilder;

impl PolicyGroupCacheBuilder {
    /// Key namespace of the cached groups.
    const NAMESPACE: &str = "ds_agent_policy";
    /// Name of the cached entity.
    const ENTITY: &str = "groups";

    /// Returns `inner` untouched with `backend: none`, or wraps it with the configured L2 cache;
    /// `secrets` are Redis's, from the vault.
    pub async fn wrap(
        inner: Arc<dyn PolicyGroupStoreTrait>,
        cache: &CacheConfig,
        secrets: Option<&CacheSecrets>,
    ) -> Outcome<Arc<dyn PolicyGroupStoreTrait>> {
        if cache.backend == CacheBackend::None {
            return Ok(inner);
        }
        let l2 = cache
            .build::<CompiledPolicyGroup>(Self::NAMESPACE, Self::ENTITY, secrets)
            .await?;
        Ok(Arc::new(CachedPolicyGroupStore::shared(inner, l2)))
    }
}
