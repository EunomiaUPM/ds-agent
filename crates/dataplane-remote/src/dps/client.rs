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

//! The hooks of a transfer turned into Data Plane Signaling calls. Hooks with no DPS call do
//! nothing; suspend, complete and terminate go out before the state changes.

use common::extensions::DataPlaneConfig;
use dataplane_api::entities::{DataAddressDto, TransferRole};
use dataplane_api::hooks::{DataPlaneFacadeTrait, DataplaneHookContext};
use ymir_core::client::ClientExt;
use ymir_core::errors::Outcome;
use ymir_core::types::http::HttpBody;
use ymir_core::utils::http_client;

use crate::dps::messages::{DataFlowMessage, DataFlowResponse, DataFlowTransition};

pub struct DpsDataPlane {
    id: String,
    endpoint: String,
    callback: Option<String>,
    labels: Vec<String>,
}

impl DpsDataPlane {
    pub fn new(config: &DataPlaneConfig) -> Self {
        Self {
            id: config.id.clone(),
            endpoint: config.endpoint.trim_end_matches('/').to_string(),
            callback: config.callback.clone(),
            labels: config.labels.clone(),
        }
    }

    /// `prepare` or `start`, answered with the address to hand on, if any.
    async fn open(
        &self,
        verb: &str,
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
            data_address: ctx.data_address.clone().map(DataAddressDto::from),
            labels: self.labels.clone(),
        };
        let url = format!("{}/dataflows/{verb}", self.endpoint);
        let answer: DataFlowResponse = http_client().post_json(&url, None, &message).await?;
        tracing::debug!(dataplane = %self.id, verb, state = ?answer.state, "dps answered");
        Ok(answer.data_address)
    }

    /// A transition of an open flow: `started`, `suspend`, `resume`, `completed`, `terminate`.
    async fn transition(&self, verb: &str, ctx: &DataplaneHookContext) -> Outcome<()> {
        let body = DataFlowTransition {
            message_id: Some(uuid::Uuid::new_v4().to_string()),
            data_address: ctx.data_address.clone().map(DataAddressDto::from),
            reason: ctx.reason.clone(),
        };
        let url = format!("{}/dataflows/{}/{verb}", self.endpoint, ctx.process_id);
        http_client()
            .post_ok(&url, None, HttpBody::json(&body)?)
            .await
    }
}

#[async_trait::async_trait]
impl DataPlaneFacadeTrait for DpsDataPlane {
    /// The consumer prepares; in push its plane answers where to receive.
    async fn on_transfer_request_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        match ctx.role {
            TransferRole::Consumer => self.open("prepare", ctx).await,
            _ => Ok(None),
        }
    }

    /// The provider's plane learns of the flow, with the consumer's sink in push.
    async fn on_transfer_request_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        match ctx.role {
            TransferRole::Provider => self.open("prepare", ctx).await,
            _ => Ok(None),
        }
    }

    /// The provider starts, and in pull hands on where to read; a restart resumes.
    async fn on_transfer_start_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        if ctx.is_restart {
            return self.transition("resume", ctx).await.map(|_| None);
        }
        match ctx.role {
            TransferRole::Provider => self.open("start", ctx).await,
            _ => Ok(None),
        }
    }

    /// The consumer's plane hears the other side started, with the address in pull.
    async fn on_transfer_start_post(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        match (ctx.role, ctx.is_restart) {
            (TransferRole::Consumer, false) => self.transition("started", ctx).await.map(|_| None),
            _ => Ok(None),
        }
    }

    async fn on_transfer_suspension_pre(
        &self,
        ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        self.transition("suspend", ctx).await.map(|_| None)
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
        self.transition("completed", ctx).await.map(|_| None)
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
        self.transition("terminate", ctx).await.map(|_| None)
    }

    async fn on_transfer_termination_post(
        &self,
        _ctx: &DataplaneHookContext,
    ) -> Outcome<Option<DataAddressDto>> {
        Ok(None)
    }
}
