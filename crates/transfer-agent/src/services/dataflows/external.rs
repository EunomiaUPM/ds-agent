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

//! The flows of other control planes as the data plane keeps them, and the agreements they run
//! under, which only their control plane knows.

use std::sync::{Arc, OnceLock};

use dataplane::entities::dataplane_transfers::DataplaneTransferDto;
use dataplane::proxy::GatedAgreement;
use dataplane::DataplaneTransferServiceTrait;
use dataplane_remote::dps::ControlPlaneTrait;
use policy_api::compiled::PolicyCompiler;
use policy_api::entities::{AgreementContext, Value};
use policy_api::odrl::{OdrlPolicy, OdrlReader};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::oauth::UserInfo;

use crate::entities::dataflow::ExternalFlow;

pub struct ExternalFlows {
    /// Bound once the dataplane module exists: its gate is built with this.
    transfers: OnceLock<Arc<dyn DataplaneTransferServiceTrait>>,
    pub control_plane: Arc<dyn ControlPlaneTrait>,
    compiler: Arc<PolicyCompiler>,
}

impl ExternalFlows {
    pub fn new(control_plane: Arc<dyn ControlPlaneTrait>, compiler: Arc<PolicyCompiler>) -> Self {
        Self {
            transfers: OnceLock::new(),
            control_plane,
            compiler,
        }
    }

    pub fn bind(&self, transfers: Arc<dyn DataplaneTransferServiceTrait>) {
        let _ = self.transfers.set(transfers);
    }

    pub fn transfers(&self) -> Outcome<&Arc<dyn DataplaneTransferServiceTrait>> {
        self.transfers
            .get()
            .ok_or_else(|| Errors::crazy("the data plane is not composed yet"))
    }

    /// The dataplane process of `id`, whoever opened it.
    pub async fn stored(&self, id: &Urn) -> Outcome<Option<DataplaneTransferDto>> {
        match self
            .transfers()?
            .get_by_process_id(&UserInfo::system(), id)
            .await
        {
            Ok(stored) => Ok(Some(stored)),
            Err(Errors::MissingResourceError { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The agreement of a flow as its control plane hands it, read and compiled; it must be the
    /// one the flow was opened with.
    pub async fn agreement(&self, flow: &ExternalFlow) -> Outcome<(OdrlPolicy, GatedAgreement)> {
        let document = self
            .control_plane
            .agreement(&flow.callback, &flow.process_id)
            .await?;
        let policy = OdrlReader::read(&document).await?;
        let (Some(id), Some(assigner), Some(assignee)) =
            (&policy.id, &policy.assigner, &policy.assignee)
        else {
            return Err(Errors::validation(
                "the agreement lacks its id or one of its parties",
            ));
        };
        if flow.agreement_id.as_ref().is_some_and(|asked| asked != id) {
            return Err(Errors::validation(format!(
                "the control plane answered agreement {id}, not the one of the flow"
            )));
        }
        let agreement = AgreementContext {
            id: id.clone(),
            assigner: assigner.clone(),
            assignee: assignee.clone(),
            signed_at: document["timestamp"]
                .as_str()
                .and_then(|t| Value::parse_date_time(t).ok()),
            valid_until: None,
            active: true,
        };
        let compiled = self
            .compiler
            .compile(&policy)
            .map_err(|violations| violations.into_errors())?;
        let policies = vec![Arc::new(compiled)];
        Ok((
            policy,
            GatedAgreement {
                agreement,
                policies,
                credentials: None,
            },
        ))
    }
}
