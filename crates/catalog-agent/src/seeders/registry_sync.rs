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

//! Tells auth which datasets the catalog holds.

use std::sync::Arc;

use async_trait::async_trait;
use ymir_core::errors::Outcome;
use ymir_module_loader::{BootPhase, BootSeeder};

use crate::entities::resource_kind::ResourceKind;
use crate::setup::context::AppContext;

/// Registers with auth the datasets already in the catalog, which writes keep up to date after.
pub struct RegistrySync {
    ctx: Arc<AppContext>,
}

impl RegistrySync {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }
}

#[async_trait]
impl BootSeeder for RegistrySync {
    fn name(&self) -> &'static str {
        "dataset-registry-sync"
    }

    /// In-process, so peers are granted the published datasets from the first request.
    fn phase(&self) -> BootPhase {
        BootPhase::BeforeServe
    }

    /// Also queues every dataset's projection again, repairing any lost before a restart.
    async fn seed(&self) -> Outcome<()> {
        self.ctx.registry().resync().await;
        if let Some(main) = self
            .ctx
            .repos
            .resource_repo()
            .get_main(ResourceKind::Catalog)
            .await?
        {
            if let Err(e) = self.ctx.registry().project(&main).await {
                tracing::warn!(error = %e, "auth projections not queued");
            }
        }
        Ok(())
    }
}
