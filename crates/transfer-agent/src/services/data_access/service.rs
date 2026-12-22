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

//! Control-plane adapter for [`TransferPolicyPortTrait`]: resolves a transfer's persisted
//! [`CompiledPolicyGroup`] and delegates atomic `runtime_state` mutations to [`PolicyGroupStoreTrait`].

use std::sync::Arc;

use common_access::facades::agreement::{AgreementFacadeTrait, HeldAgreement};
use dataplane::proxy::{ResolvedTransferPolicies, TransferPolicyPortTrait};
use policy_api::entities::{
    AgreementContext, CompiledPolicyGroup, CompiledPolicyItem, NewCompiledPolicyGroup,
    PolicyFamily, PolicyGroupStatus, PolicyTarget, UseReservationOutcome, Value,
};
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_api::services::store::PolicyStoreTrait;
use urn::Urn;
use ymir_core::errors::{Errors, NotFoundExt, Outcome};
use ymir_oauth::OwnerScope;

use crate::data::repo::transfer_process::TransferProcessRepoTrait;
use crate::entities::dataflow::ExternalFlow;
use crate::services::dataflows::ExternalFlows;
use crate::services::policy_store::AgreementPolicyStore;

pub struct DataAccessAgreements {
    processes: Arc<dyn TransferProcessRepoTrait>,
    agreements: Arc<dyn AgreementFacadeTrait>,
    loader: Arc<AgreementPolicyStore>,
    flows: Option<Arc<ExternalFlows>>,
}

impl DataAccessAgreements {
    /// Creates the control-plane policy port adapter over transfer processes and persisted groups.
    pub fn new(
        processes: Arc<dyn TransferProcessRepoTrait>,
        agreements: Arc<dyn AgreementFacadeTrait>,
        loader: Arc<AgreementPolicyStore>,
        flows: Option<Arc<ExternalFlows>>,
    ) -> Self {
        Self {
            processes,
            agreements,
            loader,
            flows,
        }
    }

    /// Shared [`PolicyGroupStoreTrait`] used for atomic `runtime_state` mutations.
    fn groups(&self) -> &Arc<dyn PolicyGroupStoreTrait> {
        self.loader.groups()
    }

    /// Resolves and materializes the compiled group of an external DPS control plane's flow.
    async fn external(&self, id: &Urn) -> Outcome<Option<ResolvedTransferPolicies>> {
        let Some(flows) = &self.flows else {
            return Ok(None);
        };
        let Some(flow) = flows.stored(id).await?.as_ref().and_then(ExternalFlow::of) else {
            return Ok(None);
        };
        if let Some(asked_id) = &flow.agreement_id {
            let group_id = CompiledPolicyGroup::agreement_group_id(asked_id);
            if let Some(existing) = self.groups().get_group(&group_id).await? {
                return Ok(Some(ResolvedTransferPolicies {
                    agreement_id: asked_id.clone(),
                    group: existing,
                }));
            }
        }
        let (policy, new_group) = flows.agreement(&flow).await?;
        let agreement_id = policy.id.unwrap_or_default();
        let group = match self.groups().get_group(&new_group.group_id).await? {
            Some(existing) => existing,
            None => self.groups().put_group(&new_group).await?,
        };
        Ok(Some(ResolvedTransferPolicies {
            agreement_id,
            group,
        }))
    }

    /// Fallback materialization when a test double provides an agreement without a persisted group.
    async fn materialize_fallback(&self, agreement_id: &Urn) -> Outcome<CompiledPolicyGroup> {
        let held = self.agreements.get_agreement(agreement_id).await?;
        let plans = self
            .loader
            .policies(&PolicyTarget::Agreement(agreement_id.to_string()))
            .await?;
        let cx = Self::context_of(&held);
        let items = plans
            .iter()
            .enumerate()
            .map(|(idx, plan)| CompiledPolicyItem {
                seq: i32::try_from(idx).unwrap_or(i32::MAX),
                source_id: plan.id().to_string(),
                engine: plan.engine().to_string(),
                plan: plan.clone(),
            })
            .collect();
        self.groups()
            .put_group(&NewCompiledPolicyGroup {
                group_id: CompiledPolicyGroup::agreement_group_id(agreement_id.as_str()),
                family: PolicyFamily::Contract,
                status: PolicyGroupStatus::Active,
                assigner: Some(cx.assigner),
                assignee: Some(cx.assignee),
                signed_at: cx.signed_at,
                valid_from: cx.signed_at,
                valid_until: cx.valid_until,
                runtime_state: NewCompiledPolicyGroup::initial_runtime_state(&plans),
                policies: items,
            })
            .await
    }

    /// Builds an [`AgreementContext`] from a facade-provided [`HeldAgreement`].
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
impl TransferPolicyPortTrait for DataAccessAgreements {
    async fn resolve_group(&self, transfer_process_id: &Urn) -> Outcome<ResolvedTransferPolicies> {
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
        // Load raw status without `ensure_holds` so `Fulfilled` reaches the PEP as 410 Gone + `UsesExhausted`.
        let group = match self.loader.load_raw_group(&agreement_id).await? {
            Some(group) => group,
            None => self.materialize_fallback(&agreement_id).await?,
        };
        Ok(ResolvedTransferPolicies {
            agreement_id: agreement_id.to_string(),
            group,
        })
    }

    async fn reserve_use(
        &self,
        group_id: &str,
        limit: Option<u64>,
    ) -> Outcome<UseReservationOutcome> {
        self.groups().reserve_use(group_id, limit).await
    }

    async fn refund_use(&self, group_id: &str) -> Outcome<()> {
        self.groups().refund_use(group_id).await
    }
}
