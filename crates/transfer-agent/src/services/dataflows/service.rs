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

//! Signaling calls turned into the hooks of the native data plane.

use std::str::FromStr;
use std::sync::Arc;

use dataplane::entities::dataplane_transfers::{
    DataplaneTransferDto, EditDataplaneTransferDto, TransferState,
};
use dataplane_api::entities::DataplaneSignal;
use dataplane_api::entities::{
    TransferContextConnectorRole, TransferDirection, TransferProfile, TransferRole,
};
use dataplane_api::hooks::DataPlaneFacadeTrait;
use dataplane_remote::signaling::messages::{
    DataFlowMessage, DataFlowResponse, DataFlowStatus, DataFlowTransition, FlowMove, FlowNotice,
    FlowOpening,
};
use urn::Urn;
use ymir_core::errors::{BadFormat, Errors, NotFoundExt, Outcome};
use ymir_core::types::access::UserInfo;

use crate::entities::dataflow::ExternalFlow;
use crate::errors::TransferErrors;
use crate::services::connector_lookup::ConnectorLookup;
use crate::services::dataflows::{DataflowServiceTrait, ExternalFlows};
use crate::setup::context::AppContext;

pub struct DataflowService {
    ctx: Arc<AppContext>,
    native: Arc<dyn DataPlaneFacadeTrait>,
    flows: Arc<ExternalFlows>,
}

impl DataflowService {
    /// `native` is our data plane, always the one that serves the `flows` of others.
    pub fn new(
        ctx: Arc<AppContext>,
        native: Arc<dyn DataPlaneFacadeTrait>,
        flows: Arc<ExternalFlows>,
    ) -> Self {
        Self { ctx, native, flows }
    }

    fn bad(reason: impl Into<String>) -> Errors {
        Errors::format(BadFormat::Received, reason.into())
    }

    /// What `message` asks for. `start` is the provider's; `prepare` the consumer's unless it
    /// says otherwise.
    fn flow(opening: FlowOpening, message: &DataFlowMessage) -> Outcome<ExternalFlow> {
        let role = match (opening, message.role) {
            (FlowOpening::Start, _) | (_, Some(TransferRole::Provider)) => TransferRole::Provider,
            _ => TransferRole::Consumer,
        };
        let profile = message.profile.as_deref().unwrap_or_default();
        Ok(ExternalFlow {
            id: ExternalFlow::urn(&message.data_flow_id)?,
            role,
            profile: TransferProfile::of_name(profile)
                .ok_or_else(|| Self::bad(format!("profile \"{profile}\" is not served here")))?,
            callback: message
                .callback_address
                .clone()
                .ok_or_else(|| Self::bad("callbackAddress is required"))?,
            process_id: message.process_id.clone(),
            agreement_id: message.agreement_id.clone(),
            counter_party_id: message.counter_party_id.clone(),
            completed: false,
        })
    }

    /// The connector that serves the agreement's dataset in the flow's profile.
    async fn connector(&self, flow: &ExternalFlow) -> Outcome<TransferContextConnectorRole> {
        if flow.role != TransferRole::Provider {
            return Ok(TransferContextConnectorRole::ConsumerNotHavingConnector);
        }
        let (agreement, _) = self.flows.agreement(flow).await?;
        let target = agreement.target.unwrap_or_default();
        let dataset = Urn::from_str(&target)
            .map_err(|_| Errors::validation("the agreement has no URN target"))?;
        let distribution = self
            .ctx
            .ports
            .catalog
            .get_distributions(&dataset)
            .await?
            .into_iter()
            .find(|d| {
                let format = d.dct_format.as_deref().unwrap_or_default();
                TransferProfile::of_format(format) == Some(flow.profile)
            })
            .or_not_found(&dataset, "distribution in the profile of the flow")?;
        let connector = ConnectorLookup::new(self.ctx.clone())
            .of_distribution(&distribution)
            .await?;
        Ok(TransferContextConnectorRole::ProviderHavingConnector(
            Box::new(connector),
        ))
    }

    async fn store(&self, stored: &DataplaneTransferDto, flow: &ExternalFlow) -> Outcome<()> {
        let id = Urn::from_str(&stored.inner.id)?;
        let edit = EditDataplaneTransferDto {
            fields: Some(flow.fields()),
            ..Default::default()
        };
        self.flows
            .transfers()?
            .edit(&UserInfo::system(), &id, &edit)
            .await?;
        Ok(())
    }

    /// Opens a new flow in the data plane and answers where the consumer receives, in push.
    async fn prepare(
        &self,
        flow: &ExternalFlow,
        message: DataFlowMessage,
    ) -> Outcome<DataFlowResponse> {
        // The native plane takes a consumer with an address for a push one, whatever the profile.
        let sink = match flow.profile.direction() {
            TransferDirection::Push => Some(
                message
                    .data_address
                    .ok_or_else(|| Self::bad("a push flow needs a dataAddress"))?,
            ),
            TransferDirection::Pull => None,
        };
        let hooks = flow.hooks(self.connector(flow).await?, sink, None);
        let address = match flow.role {
            TransferRole::Provider => self.native.on_transfer_request_post(&hooks).await?,
            _ => self.native.on_transfer_request_pre(&hooks).await?,
        };
        let stored = self
            .flows
            .stored(&flow.id)
            .await?
            .or_not_found(&flow.id, "data flow")?;
        self.store(&stored, flow).await?;
        Ok(Self::answer(address, "PREPARED"))
    }

    /// Starts an open flow of the provider and answers where to read, in pull.
    async fn start(&self, flow: &ExternalFlow, restart: bool) -> Outcome<DataFlowResponse> {
        let connector = TransferContextConnectorRole::ConsumerNotHavingConnector;
        let mut hooks = flow.hooks(connector, None, None);
        hooks.is_restart = restart;
        let address = self.native.on_transfer_start_pre(&hooks).await?;
        hooks.resolved_data_address = address.clone().map(Into::into);
        self.native.on_transfer_start_post(&hooks).await?;
        Ok(Self::answer(address, "STARTED"))
    }

    fn answer(
        data_address: Option<dataplane_api::entities::DataAddressDto>,
        state: &str,
    ) -> DataFlowResponse {
        DataFlowResponse {
            dataplane_id: Some("eunomia-native".into()),
            data_address,
            state: Some(state.into()),
        }
    }

    /// The flow `id` of another control plane; a transfer of ours is as good as missing.
    async fn find(&self, id: &str) -> Outcome<(DataplaneTransferDto, ExternalFlow)> {
        let id = ExternalFlow::urn(id)?;
        let stored = self.flows.stored(&id).await?;
        stored
            .and_then(|stored| ExternalFlow::of(&stored).map(|flow| (stored, flow)))
            .or_not_found(&id, "data flow")
    }

    /// Takes the flow down in the data plane, as completed or as terminated.
    async fn end(
        &self,
        stored: &DataplaneTransferDto,
        mut flow: ExternalFlow,
        completed: bool,
        reason: Option<String>,
    ) -> Outcome<()> {
        if stored.inner.state == TransferState::Terminated {
            return Ok(());
        }
        let connector = TransferContextConnectorRole::ConsumerNotHavingConnector;
        let hooks = flow.hooks(connector, None, reason);
        if completed {
            self.native.on_transfer_completion_pre(&hooks).await?;
            self.native.on_transfer_completion_post(&hooks).await?;
            flow.completed = true;
            return self.store(stored, &flow).await;
        }
        self.native.on_transfer_termination_pre(&hooks).await?;
        self.native.on_transfer_termination_post(&hooks).await?;
        Ok(())
    }
}

#[async_trait::async_trait]
impl DataflowServiceTrait for DataflowService {
    #[tracing::instrument(level = "info", skip_all, err, fields(flow = %message.data_flow_id, %opening))]
    async fn open(
        &self,
        opening: FlowOpening,
        message: DataFlowMessage,
    ) -> Outcome<DataFlowResponse> {
        let asked = Self::flow(opening, &message)?;
        let known = match self.flows.stored(&asked.id).await? {
            None => None,
            Some(stored) => Some(
                ExternalFlow::of(&stored)
                    .ok_or_else(|| Errors::foreign_flow(asked.id.to_string()))?,
            ),
        };
        match (opening, known) {
            (FlowOpening::Prepare, None) => self.prepare(&asked, message).await,
            (FlowOpening::Prepare, Some(_)) => Err(Errors::flow_open(asked.id.to_string())),
            (FlowOpening::Start, Some(flow)) if flow.role == TransferRole::Provider => {
                self.start(&flow, false).await
            }
            (FlowOpening::Start, Some(_)) => {
                Err(Self::bad("a consumer flow is told started, not to start"))
            }
            (FlowOpening::Start, None) => {
                self.prepare(&asked, message).await?;
                self.start(&asked, false).await
            }
        }
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(flow = %id, %to))]
    async fn transition(&self, id: &str, to: FlowMove, body: DataFlowTransition) -> Outcome<()> {
        let (stored, flow) = self.find(id).await?;
        let connector = TransferContextConnectorRole::ConsumerNotHavingConnector;
        match to {
            FlowMove::Started if flow.role == TransferRole::Provider => {
                Err(Self::bad("only a consumer flow is told started"))
            }
            FlowMove::Started => {
                let hooks = flow.hooks(connector, body.data_address, body.reason);
                self.native.on_transfer_start_post(&hooks).await?;
                Ok(())
            }
            FlowMove::Suspend => {
                let hooks = flow.hooks(connector, None, body.reason);
                self.native.on_transfer_suspension_pre(&hooks).await?;
                self.native.on_transfer_suspension_post(&hooks).await?;
                Ok(())
            }
            FlowMove::Resume => self.start(&flow, true).await.map(|_| ()),
            FlowMove::Completed => self.end(&stored, flow, true, body.reason).await,
            FlowMove::Terminate => self.end(&stored, flow, false, body.reason).await,
        }
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(flow = %id))]
    async fn status(&self, id: &str) -> Outcome<DataFlowStatus> {
        let (stored, flow) = self.find(id).await?;
        Ok(DataFlowStatus {
            data_flow_id: id.to_string(),
            state: flow.signaling_state(&stored.inner.state).to_string(),
        })
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(flow = %signal.transfer_process_id()))]
    async fn notify(&self, signal: &DataplaneSignal) -> Outcome<bool> {
        let Some(stored) = self.flows.stored(signal.transfer_process_id()).await? else {
            return Ok(false);
        };
        let Some(flow) = ExternalFlow::of(&stored) else {
            return Ok(false);
        };
        let (notice, body) = FlowNotice::of(signal);
        // The flow ends here even if its control plane cannot be told.
        let (callback, process_id) = (flow.callback.clone(), flow.process_id.clone());
        let ended = match notice {
            FlowNotice::Completed => self.end(&stored, flow, true, None).await,
            FlowNotice::Errored => self.end(&stored, flow, false, body.reason.clone()).await,
            FlowNotice::Prepared | FlowNotice::Started => Ok(()),
        };
        if let Err(e) = ended {
            tracing::warn!(error = %e, "data flow not taken down");
        }
        let told = self
            .flows
            .control_plane
            .notify(&callback, &process_id, notice, body)
            .await;
        if let Err(e) = told {
            tracing::warn!(error = %e, %notice, "control plane not told of its flow");
        }
        Ok(true)
    }
}
