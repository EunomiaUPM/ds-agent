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

//! `DataAccessGate`: the PEP of the dataplane. Each data request is decided at `DataAccess`
//! against the agreement of its transfer, and a use is reserved before it is served.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use policy_api::compiled::CompiledPolicy;
use policy_api::entities::{
    AgreementContext, EvalContextBuilder, HeldCredentials, PolicyFamily, PolicyPhase,
    RequestContext, UsageContext,
};
use policy_api::services::decision::{DecisionRequest, PolicyDecisionPointTrait};
use urn::Urn;
use ymir_core::errors::Outcome;

use crate::proxy::usage::UsageCounter;

/// The agreement a transfer runs under, as the control plane knows it.
#[derive(Clone)]
pub struct GatedAgreement {
    pub agreement: AgreementContext,
    pub policies: Vec<Arc<CompiledPolicy>>,
    /// What its assignee held when it was loaded; none without a source of credentials.
    pub credentials: Option<HeldCredentials>,
}

/// What the gate asks the control plane; transfer implements it.
#[mockall::automock]
#[async_trait::async_trait]
pub trait TransferAgreementsTrait: Send + Sync {
    async fn agreement_of(&self, transfer_process_id: &Urn) -> Outcome<GatedAgreement>;
}

/// A use taken from the agreement; give it back if the data was not served.
#[derive(Debug, Clone, PartialEq)]
pub struct UseReservation {
    pub agreement_id: String,
}

#[derive(Debug, PartialEq)]
pub enum Admission {
    /// Serve; with a reservation when the agreement counts uses.
    Admitted(Option<UseReservation>),
    /// 403, with the reasons.
    Denied(String),
    /// 410: the agreement has no uses left.
    Exhausted { agreement_id: String },
}

pub struct DataAccessGate {
    agreements: Arc<dyn TransferAgreementsTrait>,
    pdp: Arc<dyn PolicyDecisionPointTrait>,
    usage: Arc<UsageCounter>,
    /// Agreements by transfer; a short life bounds how long an ended agreement, or a credential
    /// that no longer holds, still serves.
    l1: RwLock<HashMap<String, (Instant, GatedAgreement)>>,
}

impl DataAccessGate {
    pub const HTTP_PULL: &'static str = "dataplane.http.pull";
    pub const PUSH_DELIVERY: &'static str = "dataplane.push.delivery";
    const L1_TTL: Duration = Duration::from_secs(30);

    pub fn new(
        agreements: Arc<dyn TransferAgreementsTrait>,
        pdp: Arc<dyn PolicyDecisionPointTrait>,
        usage: Arc<UsageCounter>,
    ) -> Self {
        Self {
            agreements,
            pdp,
            usage,
            l1: RwLock::default(),
        }
    }

    /// Decides a data request of transfer `tp`, reserving a use when it is admitted.
    pub async fn admit(
        &self,
        checkpoint: &'static str,
        tp: &Urn,
        request: Option<RequestContext>,
    ) -> Admission {
        let gated = match self.agreement(tp).await {
            Ok(gated) => gated,
            Err(e) => {
                tracing::warn!(checkpoint, transfer = %tp, error = %e, "agreement not loaded");
                return Admission::Denied(
                    "the agreement of this transfer could not be loaded".into(),
                );
            }
        };
        let agreement_id = gated.agreement.id.clone();
        let now = Utc::now();
        if !gated.agreement.holds_at(now) {
            return Admission::Denied("the agreement no longer holds".into());
        }
        let limit = gated.policies.iter().filter_map(|p| p.usage_limit()).min();
        let count = match self.usage.current(&agreement_id).await {
            Ok(count) => Some(count),
            Err(e) => {
                tracing::warn!(checkpoint, agreement = %agreement_id, error = %e, "uses unknown");
                None
            }
        };
        if let (Some(limit), Some(count)) = (limit, count) {
            if count >= limit {
                return Admission::Exhausted { agreement_id };
            }
        }

        let mut cx = EvalContextBuilder::new(now);
        cx.agreement(gated.agreement.clone());
        if let Some(held) = gated.credentials.clone() {
            cx.held(held);
        }
        if let Some(request) = request {
            cx.request(request);
        }
        if let Some(count) = count {
            cx.usage(UsageContext { count });
        }
        let phase = PolicyPhase::DataAccess;
        let decision = self
            .pdp
            .decide(&DecisionRequest {
                phase,
                family: PolicyFamily::Contract,
                action: phase.action().to_string(),
                policies: gated.policies.clone(),
                context: cx.build(),
            })
            .await;
        tracing::info!(
            checkpoint,
            agreement = %agreement_id,
            effect = ?decision.effect,
            values = ?decision.values,
            unknown = ?decision.unknown,
            "policy decision"
        );
        if !decision.is_permit() {
            let reasons: Vec<&str> = decision
                .reasons
                .iter()
                .map(|r| r.message.as_str())
                .collect();
            return Admission::Denied(if reasons.is_empty() {
                "denied by policy".into()
            } else {
                reasons.join("; ")
            });
        }
        if !gated.policies.iter().any(|p| p.counts_uses()) {
            return Admission::Admitted(None);
        }
        match self.usage.reserve(&agreement_id, limit).await {
            Ok(Some(_)) => Admission::Admitted(Some(UseReservation { agreement_id })),
            Ok(None) => Admission::Exhausted { agreement_id },
            Err(e) => {
                tracing::warn!(checkpoint, agreement = %agreement_id, error = %e, "no reservation");
                Admission::Denied("the use could not be reserved".into())
            }
        }
    }

    /// Gives back a use that was not served.
    pub async fn refund(&self, reservation: UseReservation) {
        if let Err(e) = self.usage.refund(&reservation.agreement_id).await {
            tracing::warn!(agreement = %reservation.agreement_id, error = %e, "use not refunded");
        }
    }

    /// Drops what the gate knows of a transfer's agreement, as when it ends.
    pub fn forget(&self, tp: &Urn) {
        if let Ok(mut l1) = self.l1.write() {
            l1.remove(tp.as_str());
        }
    }

    /// Drops every transfer of an agreement that changed, so the next request reloads it.
    pub fn forget_agreement(&self, agreement_id: &str) {
        if let Ok(mut l1) = self.l1.write() {
            l1.retain(|_, (_, gated)| gated.agreement.id != agreement_id);
        }
    }

    /// The live count of an agreement's uses.
    pub fn usage(&self) -> &Arc<UsageCounter> {
        &self.usage
    }

    async fn agreement(&self, tp: &Urn) -> Outcome<GatedAgreement> {
        if let Ok(l1) = self.l1.read() {
            if let Some((at, gated)) = l1.get(tp.as_str()) {
                if at.elapsed() < Self::L1_TTL {
                    return Ok(gated.clone());
                }
            }
        }
        let gated = self.agreements.agreement_of(tp).await?;
        if let Ok(mut l1) = self.l1.write() {
            l1.insert(tp.to_string(), (Instant::now(), gated.clone()));
        }
        Ok(gated)
    }
}
