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

//! The inbound flow's load step: the process, agreement, connector, role and direction a
//! typed message refers to.

use common_access::Caller;
use common_dsp::persistence::DspPersistenceTrait;
use std::str::FromStr;
use std::sync::Arc;

use urn::Urn;
use ymir_core::errors::{BadFormat, Errors, Outcome};

use dataplane_api::entities::TransferDirection;

use crate::entities::transfer_process::TransferProcess;
use crate::protocols::dsp::entities::context_common::{
    DIRECTION_PROPERTY, TransferContextProcessSlot,
};
use crate::protocols::dsp::entities::context_dsp::{TransferDspDomain, TransferDspTyped};
use crate::protocols::dsp::entities::message_types::TransferDSPMessageType;
use crate::protocols::dsp::services::dsp_persistence::service::TransferDspPersistence;
use crate::services::connector_lookup::ConnectorLookup;
use crate::setup::context::AppContext;
use dataplane_api::entities::TransferContextConnectorRole;
use dataplane_api::entities::TransferRole;

/// Loads or mints the process an inbound message refers to, with its agreement and connector.
pub struct TransferDspLoader {
    ctx: Arc<AppContext>,
    persistence: TransferDspPersistence,
}

impl TransferDspLoader {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            persistence: TransferDspPersistence::new(ctx.clone()),
            ctx,
        }
    }

    /// Resolves the domain stage of a typed message.
    #[tracing::instrument(level = "info", skip_all, err)]
    pub async fn load(
        &self,
        caller: &Caller,
        typed: TransferDspTyped,
    ) -> Outcome<TransferDspDomain> {
        let actor = caller.actor()?;
        let process = self.process_slot(&typed).await?;
        let role = match &process {
            TransferContextProcessSlot::Existing(p) => p.role(),
            // Only a request opens a process, and only a provider receives one.
            TransferContextProcessSlot::New { .. } => TransferRole::Provider,
        };
        let transfer_direction = Self::transfer_direction(&typed, &process);
        let is_restart = Self::is_restart(&typed, &process);
        let agreement_id = Self::agreement_id(&typed, &process)?;
        let agreement = self
            .ctx
            .ports
            .agreements
            .get_agreement(&agreement_id)
            .await?;
        let connector_instance = match (&process, role) {
            (TransferContextProcessSlot::New { .. }, TransferRole::Provider) => {
                let format = typed
                    .fields
                    .format
                    .as_deref()
                    .ok_or_else(|| Errors::format(BadFormat::Received, "format is required"))?;
                let connector = ConnectorLookup::new(self.ctx.clone())
                    .for_dataset(&agreement.odrl.target, format)
                    .await?;
                TransferContextConnectorRole::ProviderHavingConnector(Box::new(connector))
            }
            _ => TransferContextConnectorRole::ConsumerNotHavingConnector,
        };
        let access_enforced = role != TransferRole::Provider
            || self
                .ctx
                .enforces_access(TransferDspDomain::profile(&typed, &process));
        Ok(TransferDspDomain {
            access_enforced,
            typed,
            process,
            agreement,
            role,
            transfer_direction,
            connector_instance,
            is_restart,
            actor,
        })
    }

    /// The existing process by either pid; a request may open one.
    async fn process_slot(&self, typed: &TransferDspTyped) -> Outcome<TransferContextProcessSlot> {
        for pid in [
            typed.fields.provider_pid.as_deref(),
            typed.fields.consumer_pid.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(found) = self.persistence.hydrate_process(pid).await? {
                return Ok(TransferContextProcessSlot::Existing(Box::new(found)));
            }
        }
        if typed.message != TransferDSPMessageType::TransferRequestMessage {
            let pid = typed
                .fields
                .provider_pid
                .clone()
                .or_else(|| typed.fields.consumer_pid.clone())
                .unwrap_or_default();
            return Err(Errors::missing_resource(pid, "transfer process not found"));
        }
        let consumer_pid = typed.fields.consumer_pid.clone().ok_or_else(|| {
            Errors::format(BadFormat::Received, "new transfer requires a consumerPid")
        })?;
        Ok(TransferContextProcessSlot::New { consumer_pid })
    }

    /// The agreement named by the message, or the one the process already runs under.
    fn agreement_id(
        typed: &TransferDspTyped,
        process: &TransferContextProcessSlot,
    ) -> Outcome<Urn> {
        if let Some(id) = typed.fields.agreement_id.as_deref() {
            return Self::urn(id, "agreementId");
        }
        match process {
            TransferContextProcessSlot::Existing(p) => p
                .correlation()
                .agreement_id
                .clone()
                .ok_or_else(|| Errors::crazy("stored transfer process has no agreement")),
            TransferContextProcessSlot::New { .. } => Err(Errors::format(
                BadFormat::Received,
                "agreementId is required",
            )),
        }
    }

    /// Fixed by the request (a data address means push) and read back from the process after.
    fn transfer_direction(
        typed: &TransferDspTyped,
        process: &TransferContextProcessSlot,
    ) -> TransferDirection {
        match process {
            TransferContextProcessSlot::Existing(p) => Self::stored_direction(p),
            TransferContextProcessSlot::New { .. } if typed.fields.data_address.is_some() => {
                TransferDirection::Push
            }
            TransferContextProcessSlot::New { .. } => TransferDirection::Pull,
        }
    }

    /// A start on a suspended process resumes it rather than starting it for the first time.
    fn is_restart(typed: &TransferDspTyped, process: &TransferContextProcessSlot) -> bool {
        matches!(process, TransferContextProcessSlot::Existing(p) if p.state().0 == "SUSPENDED")
            && typed.message == TransferDSPMessageType::TransferStartMessage
    }

    fn stored_direction(process: &TransferProcess) -> TransferDirection {
        process
            .properties()
            .get(DIRECTION_PROPERTY)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or(TransferDirection::Pull)
    }

    fn urn(value: &str, field: &str) -> Outcome<Urn> {
        Urn::from_str(value).map_err(|_| {
            Errors::format(
                BadFormat::Received,
                format!("{field} is not a URN: {value}"),
            )
        })
    }
}
