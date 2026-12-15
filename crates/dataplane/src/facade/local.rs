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

//! The native data plane: the hooks drive the in-process `DataplaneManager`.

use crate::facade::strategy::HookContextExt;
use crate::DataplaneManager;
use common::extensions::ExtensionContext;
use dataplane_api::dataplane;
use dataplane_api::entities::DataAddressDto;
use dataplane_api::hooks::{DataPlaneFacadeTrait, DataplaneHookContext};
use std::sync::Arc;
use ymir_core::errors::Outcome;

/// Eunomia's own data plane, run in-process by the transfer agent.
pub struct DataPlaneLocalFacade {
    dataplane_manager: Arc<DataplaneManager>,
}

impl DataPlaneLocalFacade {
    pub fn new(dataplane_manager: Arc<DataplaneManager>) -> DataPlaneLocalFacade {
        DataPlaneLocalFacade { dataplane_manager }
    }
}

#[dataplane(
    "eunomia-native",
    profiles = [HTTP_PULL, HTTP_PUSH, KAFKA_PUSH],
    enforces_data_access
)]
impl DataPlaneFacadeTrait for DataPlaneLocalFacade {
    /// Takes the manager the composition hands over.
    fn build(cx: &ExtensionContext) -> Outcome<Self> {
        Ok(Self::new(cx.service::<DataplaneManager>()?))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_request_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.request_strategy()
            .on_request_pre(ctx, &self.dataplane_manager)
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_request_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_request_post(ctx, &self.dataplane_manager)
            .await?;
        Ok(None)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_start_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_start_pre(ctx, &self.dataplane_manager)
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_start_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_start_post(ctx, &self.dataplane_manager)
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_suspension_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_suspend_pre(ctx, &self.dataplane_manager)
            .await?;
        Ok(None)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_suspension_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_suspend_post(ctx, &self.dataplane_manager)
            .await?;
        Ok(None)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_completion_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_complete_pre(ctx, &self.dataplane_manager)
            .await?;
        Ok(None)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_completion_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_complete_post(ctx, &self.dataplane_manager)
            .await?;
        Ok(None)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_termination_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_terminate_pre(ctx, &self.dataplane_manager)
            .await?;
        Ok(None)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dataplane"))]
    async fn on_transfer_termination_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        ctx.strategy()
            .on_terminate_post(ctx, &self.dataplane_manager)
            .await?;
        Ok(None)
    }
}
