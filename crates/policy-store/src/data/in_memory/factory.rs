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

//! In-memory factory sharing one [`InMemoryPolicyGroupStore`] across scoped calls.

use std::sync::Arc;

use policy_api::services::group_store::PolicyGroupStoreTrait;
use ymir_data::repo::sea_orm::Executor;

use crate::data::factory::PolicyStoreFactoryTrait;
use crate::data::in_memory::store::InMemoryPolicyGroupStore;

#[derive(Clone, Default)]
pub struct InMemoryPolicyStoreFactory {
    store: Arc<InMemoryPolicyGroupStore>,
}

impl InMemoryPolicyStoreFactory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_store(store: Arc<InMemoryPolicyGroupStore>) -> Self {
        Self { store }
    }
}

impl PolicyStoreFactoryTrait for InMemoryPolicyStoreFactory {
    fn group_store(&self) -> Arc<dyn PolicyGroupStoreTrait> {
        self.store.clone()
    }

    fn scoped(&self, _exec: &Executor) -> Arc<dyn PolicyStoreFactoryTrait> {
        Arc::new(self.clone())
    }
}
