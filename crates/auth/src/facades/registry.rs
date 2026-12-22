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
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

//! The catalog registering its datasets with the gate in-process.

use std::sync::Arc;

use async_trait::async_trait;
use common_access::facades::auth::registry::RegistryFacadeTrait;
use common_access::registered_dataset;
use ymir_core::errors::Outcome;

use crate::modules::DatasetRegistryModule;

/// Registry port served by the gate's dataset registry in the same process.
pub struct RegistryLocalFacade {
    registry: Arc<dyn DatasetRegistryModule>,
}

impl RegistryLocalFacade {
    pub fn new(registry: Arc<dyn DatasetRegistryModule>) -> Self {
        Self { registry }
    }
}

#[async_trait]
impl RegistryFacadeTrait for RegistryLocalFacade {
    async fn sync_datasets(&self, datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        self.registry.register_datasets(datasets).await
    }

    async fn upsert_datasets(&self, datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        self.registry.upsert_datasets(datasets).await
    }

    async fn unregister_datasets(&self, ids: Vec<String>) -> Outcome<()> {
        self.registry.unregister_datasets(&ids).await
    }
}
