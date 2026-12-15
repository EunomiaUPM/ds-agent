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

//! `DataPlaneRouter`: takes the place of a fixed facade and hands each hook to the data plane of
//! the transfer.

use std::sync::Arc;

use dataplane_api::entities::DataAddressDto;
use dataplane_api::extensions::BuiltDataPlane;
use dataplane_api::hooks::{DataPlaneFacadeTrait, DataplaneHookContext};
use ymir_core::errors::{Errors, Outcome};

/// The data planes `transfer.dataplane` froze, built.
pub struct DataPlaneRouter {
    planes: Vec<BuiltDataPlane>,
}

impl DataPlaneRouter {
    pub fn new(planes: Vec<BuiltDataPlane>) -> Self {
        Self { planes }
    }

    /// The data plane serving the transfer's profile; the frozen registry allows only one per
    /// profile, so every pod and restart picks the same. Without a profile, the only one.
    fn plane(&self, ctx: &DataplaneHookContext) -> Outcome<&Arc<dyn DataPlaneFacadeTrait>> {
        if let Some(profile) = ctx.profile {
            return self
                .planes
                .iter()
                .find(|p| p.spec.profiles.contains(&profile))
                .map(|p| &p.facade)
                .ok_or_else(|| {
                    Errors::crazy(format!(
                        "no data plane serves {profile} for transfer {}",
                        ctx.process_id
                    ))
                });
        }
        match self.planes.as_slice() {
            [only] => Ok(&only.facade),
            [] => Err(Errors::crazy(format!(
                "no data plane for transfer {}",
                ctx.process_id
            ))),
            _ => Err(Errors::crazy(format!(
                "several data planes and no profile for transfer {}",
                ctx.process_id
            ))),
        }
    }
}

#[async_trait::async_trait]
impl DataPlaneFacadeTrait for DataPlaneRouter {
    async fn on_transfer_request_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_request_pre(ctx).await
    }

    async fn on_transfer_request_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_request_post(ctx).await
    }

    async fn on_transfer_start_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_start_pre(ctx).await
    }

    async fn on_transfer_start_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_start_post(ctx).await
    }

    async fn on_transfer_suspension_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_suspension_pre(ctx).await
    }

    async fn on_transfer_suspension_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_suspension_post(ctx).await
    }

    async fn on_transfer_completion_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_completion_pre(ctx).await
    }

    async fn on_transfer_completion_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_completion_post(ctx).await
    }

    async fn on_transfer_termination_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_termination_pre(ctx).await
    }

    async fn on_transfer_termination_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.plane(ctx)?.on_transfer_termination_post(ctx).await
    }
}
