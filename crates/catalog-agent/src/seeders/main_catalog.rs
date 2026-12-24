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

//! The connector's own catalog.

use std::sync::Arc;

use async_trait::async_trait;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_module_loader::{BootPhase, BootSeeder};

use crate::setup::context::AppContext;

/// Provisions the connector's main catalog and data service (idempotent).
pub struct MainCatalogProvisioner {
    ctx: Arc<AppContext>,
}

impl MainCatalogProvisioner {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }
}

#[async_trait]
impl BootSeeder for MainCatalogProvisioner {
    fn name(&self) -> &'static str {
        "main-catalog-provisioning"
    }

    /// In-process, so the main catalog is ready before the first request is served.
    fn phase(&self) -> BootPhase {
        BootPhase::BeforeServe
    }

    async fn seed(&self) -> Outcome<()> {
        let provisioned = self
            .ctx
            .main_catalog()
            .provision(&UserInfo::system())
            .await?;
        tracing::info!(
            catalog = %provisioned.catalog.id(),
            data_service = %provisioned.data_service.id(),
            "Connector catalog provisioned"
        );
        Ok(())
    }
}
