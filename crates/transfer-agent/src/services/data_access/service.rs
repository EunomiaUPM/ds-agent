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

//! The agreement of a transfer for the dataplane's gate: the process names it, the agreement
//! facade hands it over only while it holds, and the policy store compiles it once.

use std::sync::Arc;

use common::facades::agreement::{AgreementFacadeTrait, HeldAgreement};
use dataplane::proxy::{GatedAgreement, TransferAgreementsTrait};
use policy_api::entities::{AgreementContext, PolicyTarget, Value};
use policy_api::services::credentials::CredentialSource;
use policy_api::services::store::PolicyStoreTrait;
use urn::Urn;
use ymir_core::errors::{Errors, NotFoundExt, Outcome};
use ymir_oauth::OwnerScope;

use crate::data::repo::transfer_process::TransferProcessRepoTrait;
use crate::entities::dataflow::ExternalFlow;
use crate::services::dataflows::ExternalFlows;

pub struct DataAccessAgreements {
    processes: Arc<dyn TransferProcessRepoTrait>,
    agreements: Arc<dyn AgreementFacadeTrait>,
    store: Arc<dyn PolicyStoreTrait>,
    /// Set when other control planes drive our data plane: their agreements are theirs.
    flows: Option<Arc<ExternalFlows>>,
    credentials: CredentialSource,
}

impl DataAccessAgreements {
    pub fn new(
        processes: Arc<dyn TransferProcessRepoTrait>,
        agreements: Arc<dyn AgreementFacadeTrait>,
        store: Arc<dyn PolicyStoreTrait>,
        flows: Option<Arc<ExternalFlows>>,
        credentials: CredentialSource,
    ) -> Self {
        Self {
            processes,
            agreements,
            store,
            flows,
            credentials,
        }
    }

    /// The agreement of a flow another control plane opened, if `id` is one.
    async fn external(&self, id: &Urn) -> Outcome<Option<GatedAgreement>> {
        let Some(flows) = &self.flows else {
            return Ok(None);
        };
        let Some(flow) = flows.stored(id).await?.as_ref().and_then(ExternalFlow::of) else {
            return Ok(None);
        };
        let (_, mut gated) = flows.agreement(&flow).await?;
        gated.credentials = self.credentials.of(&gated.agreement.assignee).await;
        Ok(Some(gated))
    }

    /// What a policy reads of an agreement the facade handed over, so one that holds.
    pub fn context_of(held: &HeldAgreement) -> AgreementContext {
        let agreement = &held.odrl;
        AgreementContext {
            id: agreement.id.to_string(),
            assigner: agreement.assigner.clone(),
            assignee: agreement.assignee.clone(),
            signed_at: held.signed_at.or_else(|| {
                agreement
                    .timestamp
                    .as_deref()
                    .and_then(|t| Value::parse_date_time(t).ok())
            }),
            valid_until: held.valid_until,
            active: true,
        }
    }
}

#[async_trait::async_trait]
impl TransferAgreementsTrait for DataAccessAgreements {
    async fn agreement_of(&self, transfer_process_id: &Urn) -> Outcome<GatedAgreement> {
        let process = self
            .processes
            .get_transfer_process_by_id(&OwnerScope::All, transfer_process_id)
            .await?;
        let Some(process) = process else {
            return self
                .external(transfer_process_id)
                .await?
                .or_not_found(transfer_process_id, "transfer process");
        };
        let agreement_id = process.correlation().agreement_id.clone().ok_or_else(|| {
            Errors::crazy(format!("transfer {transfer_process_id} has no agreement"))
        })?;
        let agreement = self.agreements.get_agreement(&agreement_id).await?;
        let policies = self
            .store
            .policies(&PolicyTarget::Agreement(agreement_id.to_string()))
            .await?;
        let agreement = Self::context_of(&agreement);
        Ok(GatedAgreement {
            credentials: self.credentials.of(&agreement.assignee).await,
            agreement,
            policies,
        })
    }
}
