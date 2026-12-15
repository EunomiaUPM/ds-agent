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

//! The hooks of a transfer turned into signaling calls. Hooks with no call do nothing; suspend,
//! complete and terminate go out before the state changes.

use std::sync::Arc;

use common::extensions::DataPlaneConfig;
use dataplane_api::entities::{DataAddressDto, TransferRole};
use dataplane_api::hooks::{DataPlaneFacadeTrait, DataplaneHookContext};
use ymir_core::errors::Outcome;

use crate::signaling::messages::{DataFlowMessage, DataFlowTransition, FlowMove, FlowOpening};
use crate::signaling::SignalingTransport;

pub struct SignalingDataPlane {
    id: String,
    callback: Option<String>,
    labels: Vec<String>,
    transport: Arc<dyn SignalingTransport>,
}

impl SignalingDataPlane {
    pub fn new(config: &DataPlaneConfig, transport: Arc<dyn SignalingTransport>) -> Self {
        Self {
            id: config.id.clone(),
            callback: config.callback.clone(),
            labels: config.labels.clone(),
            transport,
        }
    }

    /// `prepare` or `start`, answered with the address to hand on, if any.
    async fn open(
        &self,
        opening: FlowOpening,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        let message = DataFlowMessage {
            message_id: uuid::Uuid::new_v4().to_string(),
            data_flow_id: ctx.process_id.to_string(),
            process_id: ctx.process_id.to_string(),
            agreement_id: ctx.agreement_id.clone(),
            counter_party_id: ctx.counter_party_id.clone(),
            profile: ctx.profile.map(|p| p.iri()),
            callback_address: self.callback.clone(),
            role: Some(ctx.role),
            data_address: ctx.data_address.clone().map(DataAddressDto::from),
            labels: self.labels.clone(),
        };
        let answer = self.transport.open(opening, message).await?;
        tracing::debug!(dataplane = %self.id, %opening, state = ?answer.state, "answered");
        Ok(answer.data_address)
    }

    /// A transition of the transfer's open flow, which hands on no address.
    async fn transition(
        &self,
        to: FlowMove,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        let body = DataFlowTransition {
            message_id: Some(uuid::Uuid::new_v4().to_string()),
            data_address: ctx.data_address.clone().map(DataAddressDto::from),
            reason: ctx.reason.clone(),
        };
        self.transport
            .transition(ctx.process_id.as_ref(), to, body)
            .await?;
        Ok(None)
    }
}

#[async_trait::async_trait]
impl DataPlaneFacadeTrait for SignalingDataPlane {
    /// The consumer prepares; in push its plane answers where to receive.
    async fn on_transfer_request_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        match ctx.role {
            TransferRole::Consumer => self.open(FlowOpening::Prepare, ctx).await,
            _ => Ok(None),
        }
    }

    /// The provider's plane learns of the flow, with the consumer's sink in push.
    async fn on_transfer_request_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        match ctx.role {
            TransferRole::Provider => self.open(FlowOpening::Prepare, ctx).await,
            _ => Ok(None),
        }
    }

    /// The provider starts, and in pull hands on where to read; a restart resumes.
    async fn on_transfer_start_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        if ctx.is_restart {
            return self.transition(FlowMove::Resume, ctx).await;
        }
        match ctx.role {
            TransferRole::Provider => self.open(FlowOpening::Start, ctx).await,
            _ => Ok(None),
        }
    }

    /// The consumer's plane hears the other side started, with the address in pull.
    async fn on_transfer_start_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        match (ctx.role, ctx.is_restart) {
            (TransferRole::Consumer, false) => self.transition(FlowMove::Started, ctx).await,
            _ => Ok(None),
        }
    }

    async fn on_transfer_suspension_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.transition(FlowMove::Suspend, ctx).await
    }

    async fn on_transfer_suspension_post(
        &self,
        _ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Ok(None)
    }

    async fn on_transfer_completion_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.transition(FlowMove::Completed, ctx).await
    }

    async fn on_transfer_completion_post(
        &self,
        _ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Ok(None)
    }

    async fn on_transfer_termination_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.transition(FlowMove::Terminate, ctx).await
    }

    async fn on_transfer_termination_post(
        &self,
        _ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Ok(None)
    }
}
