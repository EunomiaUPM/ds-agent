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


//! The policy groups of a process: the PostgreSQL tables, behind the configured cache.

use std::sync::Arc;

use policy_api::services::group_store::PolicyGroupStoreTrait;
use ymir_cache::entity::CacheConfig;
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;

use crate::cache::PolicyGroupCacheBuilder;
use crate::data::factory::PolicyStoreFactoryTrait;
use crate::data::sea_orm::SeaOrmPolicyStoreFactory;

/// The composed store.
pub struct PolicyStore {
    /// Reads and writes the groups, through the cache when there is one.
    pub groups: Arc<dyn PolicyGroupStoreTrait>,
    /// The same tables without cache, for writes that join a transaction.
    pub factory: Arc<dyn PolicyStoreFactoryTrait>,
}

impl PolicyStore {
    /// The credentials of the cache come from the vault.
    pub async fn compose(cache: &CacheConfig, root: &RootContext) -> Outcome<Self> {
        let factory = Arc::new(SeaOrmPolicyStoreFactory::new(root.db.clone()));
        let secrets = root.cache_secrets().await;
        let groups =
            PolicyGroupCacheBuilder::wrap(factory.group_store(), cache, secrets.as_ref()).await?;
        Ok(Self { groups, factory })
    }
}
