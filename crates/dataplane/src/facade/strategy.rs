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

use crate::facade::{
    consumer_pull::ConsumerPullStrategy, consumer_push::ConsumerPushStrategy,
    provider_pull::ProviderPullStrategy, provider_push::ProviderPushStrategy,
};
use crate::DataplaneManager;
use crate::{DataplaneAddress, DataplaneContinuation};
use dataplane_api::entities::DataAddressDto;
use dataplane_api::entities::{TransferDirection, TransferRole};
use dataplane_api::hooks::DataplaneHookContext;
use ymir_core::errors::Outcome;

#[async_trait::async_trait]
pub(crate) trait DataPlaneStrategy: Send + Sync {
    async fn on_request_pre(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_request_post(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<()>;

    async fn on_start_pre(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_start_post(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<Option<DataAddressDto>>;

    async fn on_suspend_pre(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<()>;

    async fn on_suspend_post(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<()>;

    async fn on_complete_pre(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<()>;

    async fn on_complete_post(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<()>;

    async fn on_terminate_pre(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<()>;

    async fn on_terminate_post(
        &self,
        ctx: &DataplaneHookContext,
        mgr: &DataplaneManager,
    ) -> Outcome<()>;
}

static CONSUMER_PULL: ConsumerPullStrategy = ConsumerPullStrategy;
static CONSUMER_PUSH: ConsumerPushStrategy = ConsumerPushStrategy;
static PROVIDER_PULL: ProviderPullStrategy = ProviderPullStrategy;
static PROVIDER_PUSH: ProviderPushStrategy = ProviderPushStrategy;

/// What the native data plane reads off a hook context: its strategy, continuations, address.
pub(crate) trait HookContextExt {
    fn strategy(&self) -> &'static dyn DataPlaneStrategy;
    fn request_strategy(&self) -> &'static dyn DataPlaneStrategy;
    fn continuation(&self) -> DataplaneContinuation;
    fn stopping_continuation(&self) -> DataplaneContinuation;
    fn dataplane_address(&self) -> Option<DataplaneAddress>;
}

impl HookContextExt for DataplaneHookContext {
    /// The strategy for an existing process, by our role and the transfer direction.
    fn strategy(&self) -> &'static dyn DataPlaneStrategy {
        match (self.role, self.transfer_direction) {
            (TransferRole::Consumer, TransferDirection::Pull) => &CONSUMER_PULL,
            (TransferRole::Consumer, TransferDirection::Push) => &CONSUMER_PUSH,
            (TransferRole::Provider, TransferDirection::Pull) => &PROVIDER_PULL,
            // Provider/Push, and Relay (not a data-plane role) fall back to provider push.
            _ => &PROVIDER_PUSH,
        }
    }

    /// The strategy for the consumer's own request: push when it carries a data address.
    fn request_strategy(&self) -> &'static dyn DataPlaneStrategy {
        if self.data_address.is_some() {
            &CONSUMER_PUSH
        } else {
            &CONSUMER_PULL
        }
    }

    /// Continuation carrying this hook's diagnostic reason.
    fn continuation(&self) -> DataplaneContinuation {
        DataplaneContinuation::with_reason(self.process_id.clone(), self.reason.clone())
    }

    /// Continuation for an intermediate stop immediately before completion or termination.
    fn stopping_continuation(&self) -> DataplaneContinuation {
        let reason = self
            .reason
            .as_ref()
            .map(|r| format!("Stopping before final transition; {r}"));
        DataplaneContinuation::with_reason(self.process_id.clone(), reason)
    }

    /// The message's data address as the dataplane takes it; the endpoint is required there.
    fn dataplane_address(&self) -> Option<DataplaneAddress> {
        self.data_address
            .clone()
            .map(|address| DataplaneAddress::from(DataAddressDto::from(address)))
    }
}
