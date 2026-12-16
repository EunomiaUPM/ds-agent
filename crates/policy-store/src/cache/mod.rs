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

//! Optional L2 `read-through` cache over [`PolicyGroupStoreTrait`] built on `ymir_boot::cache`.

pub mod cached_store;

use std::sync::Arc;

use common::config::types::cache::CacheType;
use common::config::types::traits::CacheConfigTrait;
use policy_api::entities::CompiledPolicyGroup;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use ymir_boot::cache::{RedisCacheConnectorTrait, UtilsCacheTrait};
use ymir_core::errors::{Errors, Outcome};

pub use cached_store::CachedPolicyGroupStore;

/// Redis L2 adapter for [`CompiledPolicyGroup`] reusing `ymir_boot::cache::EntityCacheTrait`.
pub struct PolicyGroupCacheForRedis {
    redis_connection: redis::aio::MultiplexedConnection,
}

impl PolicyGroupCacheForRedis {
    /// Wraps a multiplexed Redis connection under the `ds_agent_policy` key namespace.
    pub fn new(redis_connection: redis::aio::MultiplexedConnection) -> Self {
        Self { redis_connection }
    }
}

impl UtilsCacheTrait for PolicyGroupCacheForRedis {
    type Dto = CompiledPolicyGroup;

    fn key_namespace(&self) -> &str {
        "ds_agent_policy"
    }
}

impl RedisCacheConnectorTrait for PolicyGroupCacheForRedis {
    type Dto = CompiledPolicyGroup;

    fn get_conn(&self) -> redis::aio::MultiplexedConnection {
        self.redis_connection.clone()
    }

    fn get_entity_name(&self) -> &str {
        "groups"
    }
}

/// Wires an optional L2 cache in front of a primary [`PolicyGroupStoreTrait`] per [`CacheType`].
pub struct PolicyGroupCacheBuilder;

impl PolicyGroupCacheBuilder {
    /// Returns `inner` untouched on `CacheType::Noop`, or wraps it with Redis L2 on `CacheType::Redis`.
    pub async fn wrap<C: CacheConfigTrait>(
        inner: Arc<dyn PolicyGroupStoreTrait>,
        config: &C,
    ) -> Outcome<Arc<dyn PolicyGroupStoreTrait>> {
        match config.cache_config().cache_type {
            CacheType::Noop => Ok(inner),
            CacheType::Redis => {
                let conn = redis::Client::open(config.get_full_cache_url()?)
                    .map_err(|e| Errors::crazy("policy store: invalid redis url").with_source(e))?
                    .get_multiplexed_async_connection()
                    .await
                    .map_err(|e| {
                        Errors::crazy("policy store: redis connection failed").with_source(e)
                    })?;
                Ok(Arc::new(CachedPolicyGroupStore::new(
                    inner,
                    PolicyGroupCacheForRedis::new(conn),
                )))
            }
            ref other => Err(Errors::crazy(format!(
                "cache type {other:?} is not supported by policy-store"
            ))),
        }
    }
}
