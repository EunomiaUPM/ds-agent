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

//! `DataAccessGate` implementation: evaluates `DataAccess` over `TransferPolicyPortTrait`,
//! demand-driven `CachedCredentialSource`, and `PolicyDecisionPointTrait` with cascading L1 TTL.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use policy_api::entities::{
    CompiledPolicyGroup, EvalContextBuilder, PolicyFamily, PolicyGroupStatus, PolicyPhase,
    UsageContext, UseReservationOutcome,
};
use policy_api::services::credentials::{CachedCredentialSource, CredentialSource};
use policy_api::services::decision::{DecisionRequest, PolicyDecisionPointTrait};
use urn::Urn;
use ymir_core::errors::Outcome;

use crate::proxy::gate::{
    Admission, ResolvedTransferPolicies, TransferPolicyPortTrait, UseReservation,
};

pub struct DataAccessGate {
    policies: Arc<dyn TransferPolicyPortTrait>,
    pdp: Arc<dyn PolicyDecisionPointTrait>,
    credentials: CachedCredentialSource,
    default_ttl: Duration,
    l1: RwLock<HashMap<String, (Instant, ResolvedTransferPolicies)>>,
}

impl DataAccessGate {
    pub const HTTP_PULL: &'static str = "dataplane.http.pull";
    pub const PUSH_DELIVERY: &'static str = "dataplane.push.delivery";
    pub const DEFAULT_L1_TTL: Duration = Duration::from_secs(10);

    /// Builds a PEP gate over `policies` (PRP), `pdp`, and `credentials` (PIP) with a `10s` default TTL.
    pub fn new(
        policies: Arc<dyn TransferPolicyPortTrait>,
        pdp: Arc<dyn PolicyDecisionPointTrait>,
        credentials: CredentialSource,
    ) -> Self {
        Self {
            policies,
            pdp,
            credentials: CachedCredentialSource::from_source(&credentials, Self::DEFAULT_L1_TTL),
            default_ttl: Self::DEFAULT_L1_TTL,
            l1: RwLock::default(),
        }
    }

    /// Overrides the default L1 cache TTL used when a transfer specifies none.
    pub fn with_default_ttl(mut self, ttl: Duration) -> Self {
        self.default_ttl = ttl;
        self
    }

    /// Decides a data request using the gate's default L1 TTL.
    pub async fn admit(&self, checkpoint: &'static str, tp: &Urn) -> Admission {
        self.admit_with_ttl(checkpoint, tp, self.default_ttl).await
    }

    /// Decides a data request honoring a per-transfer L1 `ttl` (`Duration::ZERO` bypasses cache).
    pub async fn admit_with_ttl(
        &self,
        checkpoint: &'static str,
        tp: &Urn,
        ttl: Duration,
    ) -> Admission {
        let resolved = match self.resolve(tp, ttl).await {
            Ok(resolved) => resolved,
            Err(e) => {
                tracing::warn!(checkpoint, transfer = %tp, error = %e, "agreement not loaded");
                return Admission::Denied(
                    "the agreement of this transfer could not be loaded".into(),
                );
            }
        };
        let agreement_id = resolved.agreement_id.clone();
        // Check `Fulfilled` before `holds_at` so spent agreements answer 410 Gone + `UsesExhausted` (not 403).
        if resolved.group.status == PolicyGroupStatus::Fulfilled {
            self.forget(tp);
            return Admission::Exhausted { agreement_id };
        }
        let now = Utc::now();
        if !resolved.group.holds_at(now) {
            self.forget(tp);
            return Admission::Denied("the agreement no longer holds".into());
        }

        // Reserve atomically before `pdp.decide` (1 DB round-trip, race-free on `Or`); compensate on deny.
        let counts_uses = resolved
            .group
            .uses_state(CompiledPolicyGroup::USES_STATE_KEY);
        let (usage_count, reservation) = if counts_uses {
            let group_id = resolved.group.group_id.clone();
            let limit = resolved.group.usage_limit();
            match self.policies.reserve_use(&group_id, limit).await {
                Ok(UseReservationOutcome::Reserved { previous_uses, .. }) => (
                    Some(previous_uses),
                    Some(UseReservation {
                        agreement_id: agreement_id.clone(),
                        group_id,
                    }),
                ),
                Ok(UseReservationOutcome::Exhausted { .. })
                | Ok(UseReservationOutcome::Inactive {
                    status: PolicyGroupStatus::Fulfilled,
                }) => {
                    self.forget(tp);
                    return Admission::Exhausted { agreement_id };
                }
                Ok(UseReservationOutcome::Inactive { .. }) => {
                    self.forget(tp);
                    return Admission::Denied("the agreement no longer holds".into());
                }
                Err(e) => {
                    tracing::warn!(
                        checkpoint,
                        agreement = %agreement_id,
                        error = %e,
                        "no reservation"
                    );
                    return Admission::Denied("the use could not be reserved".into());
                }
            }
        } else {
            (None, None)
        };

        let agreement_cx = resolved.group.agreement_context(&agreement_id);
        let mut cx = EvalContextBuilder::new(now);
        // Query the credentials PIP only when at least one compiled plan reads `Credentials` or `Claims`.
        if resolved.group.requires_credentials() {
            if let Some(held) = self
                .credentials
                .of_with_ttl(&agreement_cx.assignee, ttl)
                .await
            {
                cx.held(held);
            }
        }
        cx.agreement(agreement_cx);
        if let Some(count) = usage_count {
            cx.usage(UsageContext { count });
        }

        let phase = PolicyPhase::DataAccess;
        let decision = self
            .pdp
            .decide(&DecisionRequest {
                phase,
                family: PolicyFamily::Contract,
                action: phase.action().to_string(),
                policies: resolved.group.compiled_policies(),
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
            if let Some(res) = reservation {
                self.refund(res).await;
            }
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

        Admission::Admitted(reservation)
    }

    /// Gives back a reserved use that was not served.
    pub async fn refund(&self, reservation: UseReservation) {
        if let Err(e) = self.policies.refund_use(&reservation.group_id).await {
            tracing::warn!(
                agreement = %reservation.agreement_id,
                error = %e,
                "use not refunded"
            );
        }
    }

    /// Evicts a transfer's cached policy group.
    pub fn forget(&self, tp: &Urn) {
        if let Ok(mut l1) = self.l1.write() {
            l1.remove(tp.as_str());
        }
    }

    /// Evicts every transfer cached under `agreement_id`, along with its assignee's credentials.
    pub fn forget_agreement(&self, agreement_id: &str) {
        let mut assignees = Vec::new();
        if let Ok(mut l1) = self.l1.write() {
            l1.retain(|_, (_, resolved)| {
                if resolved.agreement_id == agreement_id {
                    if let Some(assignee) = &resolved.group.assignee {
                        assignees.push(assignee.clone());
                    }
                    false
                } else {
                    true
                }
            });
        }
        for assignee in assignees {
            self.credentials.evict(&assignee);
        }
    }

    /// Resolves `tp`'s policy group from L1 when `ttl` is non-zero and fresh, else queries the PRP port.
    async fn resolve(&self, tp: &Urn, ttl: Duration) -> Outcome<ResolvedTransferPolicies> {
        if !ttl.is_zero() {
            if let Ok(l1) = self.l1.read() {
                if let Some((at, resolved)) = l1.get(tp.as_str()) {
                    if at.elapsed() < ttl {
                        return Ok(resolved.clone());
                    }
                }
            }
        }
        let resolved = self.policies.resolve_group(tp).await?;
        if !ttl.is_zero() {
            if let Ok(mut l1) = self.l1.write() {
                l1.insert(tp.to_string(), (Instant::now(), resolved.clone()));
            }
        }
        Ok(resolved)
    }
}
