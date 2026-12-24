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

//! PRP storage adapters implementing [`policy_api::services::group_store::PolicyGroupStoreTrait`]:
//! PostgreSQL (`compiled_policy_groups` + `compiled_policies`), optional L2 cache, and in-memory.

pub mod cache;
pub mod data;
pub mod errors;
pub mod setup;

pub use cache::{CachedPolicyGroupStore, PolicyGroupCacheBuilder};
pub use data::factory::PolicyStoreFactoryTrait;
pub use data::in_memory::{InMemoryPolicyGroupStore, InMemoryPolicyStoreFactory};
pub use data::sea_orm::migrations::PolicyStoreMigrations;
pub use data::sea_orm::{SeaOrmPolicyGroupStore, SeaOrmPolicyStoreFactory};
pub use errors::PolicyStoreRepoErrors;
pub use setup::PolicyStore;
