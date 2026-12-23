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

//! The catalog's cache: profile projections, stamped with a generation every write bumps, and
//! the catalogs fetched from peers. The database stays the source of truth; a failing cache is
//! a miss, never an error of the request.

pub mod noop;
pub mod redis_cache;

use std::sync::Arc;

use serde_json::Value;
use ymir_cache::entity::{CacheBackend, CacheConfig, CacheSecrets};
use ymir_core::errors::{Errors, Outcome};

pub use noop::NoopCatalogCache;
pub use redis_cache::RedisCatalogCache;

/// Cached projections and peer catalogs.
#[mockall::automock]
#[async_trait::async_trait]
pub trait CatalogCacheTrait: Send + Sync {
    /// The current generation; projections cached under an older one are never read.
    async fn generation(&self) -> u64;
    /// Moves to a new generation: every cached projection is stale from now on.
    async fn invalidate(&self);
    async fn get_projection(&self, key: &str) -> Option<Value>;
    /// Reads the current generation and projection in one round-trip, using L1 when valid.
    async fn get_versioned_projection(
        &self,
        profile: &str,
        root: &str,
        reader: &str,
    ) -> (u64, Option<Value>);
    async fn put_projection(&self, key: &str, projection: &Value);
    async fn get_peer_catalog(&self, user_id: &str, peer_id: &str) -> Outcome<Option<Value>>;
    async fn put_peer_catalog(&self, user_id: &str, peer_id: &str, catalog: &Value) -> Outcome<()>;
}

/// Keys of cached projections.
pub struct ProjectionKey;

impl ProjectionKey {
    /// Unversioned projection key prefix `{profile}:{root}:{reader}`.
    pub fn prefix(profile: &str, root: &str, reader: &str) -> String {
        format!("{profile}:{root}:{reader}")
    }

    /// One profile's projection of one root, for one kind of reader, at one generation.
    pub fn of(profile: &str, root: &str, reader: &str, generation: u64) -> String {
        format!("{profile}:{root}:{reader}:{generation}")
    }
}

/// Building the cache the configuration asks for.
pub struct CatalogCacheFactory;

impl CatalogCacheFactory {
    /// Redis, or no cache at all, as `cache.backend` says; `secrets` are Redis's, from the vault,
    /// and `agent` tells this agent's entries from those of others on the same Redis.
    pub async fn from_config(
        agent: &str,
        cache: &CacheConfig,
        secrets: Option<&CacheSecrets>,
    ) -> Outcome<Arc<dyn CatalogCacheTrait>> {
        match cache.backend {
            CacheBackend::Redis => {
                let connection = ::redis::Client::open(cache.redis_url(secrets))
                    .map_err(|e| Errors::crazy("Error creating Redis client").with_source(e))?
                    .get_multiplexed_async_connection()
                    .await
                    .map_err(|e| Errors::crazy("Redis connection failed").with_source(e))?;
                Ok(Arc::new(RedisCatalogCache::new(connection, agent)))
            }
            CacheBackend::None => Ok(Arc::new(NoopCatalogCache)),
            CacheBackend::Memory => Err(Errors::crazy(
                "cache backend memory is not supported by the catalog agent",
            )),
        }
    }
}
