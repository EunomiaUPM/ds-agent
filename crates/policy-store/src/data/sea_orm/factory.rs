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

//! SeaORM factory producing transaction-aware [`SeaOrmPolicyGroupStore`] instances.

use std::sync::Arc;

use policy_spi::services::group_store::PolicyGroupStoreTrait;
use ymir_data::repo::sea_orm::Executor;

use crate::data::factory::PolicyStoreFactoryTrait;
use crate::data::sea_orm::store::SeaOrmPolicyGroupStore;

pub struct SeaOrmPolicyStoreFactory {
    db: Executor,
}

impl SeaOrmPolicyStoreFactory {
    pub fn new(db: impl Into<Executor>) -> Self {
        Self { db: db.into() }
    }
}

impl PolicyStoreFactoryTrait for SeaOrmPolicyStoreFactory {
    fn group_store(&self) -> Arc<dyn PolicyGroupStoreTrait> {
        Arc::new(SeaOrmPolicyGroupStore::new(self.db.clone()))
    }

    fn scoped(&self, exec: &Executor) -> Arc<dyn PolicyStoreFactoryTrait> {
        Arc::new(Self { db: exec.clone() })
    }
}
