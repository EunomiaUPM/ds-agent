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

//! The PEP of the flows: for checkpoints that name a phase, asks governance first (only
//! discovery and negotiation have it), then loads the contract and asks the decision point.
//! Governance denies with `POLICY_HIDDEN` or `POLICY_NOT_GRANTED`, a contract with
//! `POLICY_DENIED`; `PolicyCodes::peer_view` says what a peer may learn of each.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{TimeDelta, Utc};
use common_access::facades::catalog::Capability;
use common_flow::{CheckpointExtensions, FlowTrait, PolicyStageTrait};
use common_validation::{Violation, Violations};
use ymir_core::errors::{Errors, Outcome};

use crate::checkpoint::subject::PolicySubjectTrait;
use crate::entities::codes::PolicyCodes;
use crate::entities::{EvalContextBuilder, PolicyFamily, PolicyPhase};
use crate::services::credentials::CredentialSource;
use crate::services::decision::{DecisionRequest, PolicyDecisionPointTrait};
use crate::services::governance::GovernanceGateTrait;
use crate::services::store::PolicyStoreTrait;

/// The policy stage of flow `F`, built from its frozen checkpoints.
pub struct PolicyStage<F: FlowTrait> {
    pdp: Arc<dyn PolicyDecisionPointTrait>,
    /// Contracts; a flow that decides none (the catalog) has no store.
    store: Option<Arc<dyn PolicyStoreTrait>>,
    governance: Option<Arc<dyn GovernanceGateTrait>>,
    credentials: CredentialSource,
    phases: HashMap<F::Key, (&'static str, PolicyPhase)>,
    /// How far a decision taken ahead of the use reaches: the longest an agreement holds.
    horizon: Option<TimeDelta>,
}

impl<F: FlowTrait> PolicyStage<F> {
    /// Fails at boot if a checkpoint names a phase that does not exist.
    pub fn new(
        pdp: Arc<dyn PolicyDecisionPointTrait>,
        store: Arc<dyn PolicyStoreTrait>,
        checkpoints: &CheckpointExtensions,
    ) -> Outcome<Self> {
        Ok(Self {
            pdp,
            store: Some(store),
            governance: None,
            credentials: CredentialSource::default(),
            phases: Self::phases(checkpoints)?,
            horizon: None,
        })
    }

    /// A stage that only asks governance, for a flow with no contract to decide.
    pub fn governance_only(
        pdp: Arc<dyn PolicyDecisionPointTrait>,
        gate: Arc<dyn GovernanceGateTrait>,
        checkpoints: &CheckpointExtensions,
    ) -> Outcome<Self> {
        Ok(Self {
            pdp,
            store: None,
            governance: Some(gate),
            credentials: CredentialSource::default(),
            phases: Self::phases(checkpoints)?,
            horizon: None,
        })
    }

    /// The phase of each checkpoint of the flow that names one.
    fn phases(
        checkpoints: &CheckpointExtensions,
    ) -> Outcome<HashMap<F::Key, (&'static str, PolicyPhase)>> {
        let mut phases = HashMap::new();
        for checkpoint in checkpoints.of_flow::<F>() {
            let Some(name) = checkpoint.policy else {
                continue;
            };
            let phase: PolicyPhase = name.parse().map_err(|e: String| {
                Errors::crazy(format!("checkpoint {}: {e}", checkpoint.name))
            })?;
            let key = checkpoint
                .key
                .downcast_ref::<F::Key>()
                .cloned()
                .ok_or_else(|| Errors::crazy(format!("checkpoint {}: key", checkpoint.name)))?;
            phases.insert(key, (checkpoint.name, phase));
        }
        Ok(phases)
    }

    /// Governance is asked before the contract wherever the phase has a capability.
    pub fn governed_by(mut self, gate: Arc<dyn GovernanceGateTrait>) -> Self {
        self.governance = Some(gate);
        self
    }

    /// Contracts know the credentials of whoever asks, from `source`.
    pub fn knowing_credentials(mut self, source: CredentialSource) -> Self {
        self.credentials = source;
        self
    }

    /// Phases that span time judge time constraints from now to `now + horizon`.
    pub fn spanning(mut self, horizon: TimeDelta) -> Self {
        self.horizon = Some(horizon);
        self
    }

    /// Whether governance grants the phase's capability; the denial names what is missing, and
    /// the adapter decides how much of it a peer sees.
    async fn governance(
        &self,
        checkpoint: &str,
        phase: PolicyPhase,
        facts: &impl PolicySubjectTrait,
    ) -> Result<(), Violations> {
        let (Some(capability), Some(governed), Some(gate)) =
            (phase.capability(), facts.governed(), &self.governance)
        else {
            return Ok(());
        };
        let granted = match gate.grants(&governed.resource, &governed.peer).await {
            Ok(granted) => granted,
            Err(e) => {
                tracing::warn!(checkpoint, error = %e, "governance could not be decided");
                return Err(Self::unavailable("governance could not be decided".into()));
            }
        };
        tracing::info!(
            checkpoint,
            resource = governed.resource,
            peer = governed.peer,
            capabilities = ?granted.capabilities,
            "governance decision"
        );
        if granted.grants(capability) {
            return Ok(());
        }
        let code = if granted.grants(Capability::Discover) {
            PolicyCodes::POLICY_NOT_GRANTED
        } else {
            PolicyCodes::POLICY_HIDDEN
        };
        let mut found = Violations::one(Self::violation(
            code,
            &format!(
                "governance of {} does not grant {} to {}",
                governed.resource,
                capability.key(),
                governed.peer
            ),
        ));
        for reason in &granted.reasons {
            found.push(Self::violation(code, reason));
        }
        Err(found)
    }

    fn unavailable(message: String) -> Violations {
        Violations::one(Self::violation(PolicyCodes::POLICY_UNAVAILABLE, &message))
    }

    /// The code's name leads the message, so a peer reading only reasons sees it.
    fn violation(code: common_validation::ViolationCode, message: &str) -> Violation {
        let name = PolicyCodes::name(code).unwrap_or("POLICY");
        Violation::new("policy", code, format!("{name}: {message}"))
    }
}

#[async_trait::async_trait]
impl<F> PolicyStageTrait<F> for PolicyStage<F>
where
    F: FlowTrait,
    F::Facts: PolicySubjectTrait,
{
    async fn authorize(
        &self,
        _caller: &F::Caller,
        key: &F::Key,
        facts: &F::Facts,
    ) -> Result<(), Violations> {
        let Some((checkpoint, phase)) = self.phases.get(key).copied() else {
            return Ok(());
        };
        self.governance(checkpoint, phase, facts).await?;
        let Some(target) = facts.contract() else {
            return Ok(());
        };
        let Some(store) = &self.store else {
            return Err(Self::unavailable(format!(
                "no contract store for {target:?}"
            )));
        };
        let policies = match store.policies(&target).await {
            Ok(policies) if !policies.is_empty() => policies,
            Ok(_) => return Err(Self::unavailable(format!("no policy governs {target:?}"))),
            Err(e) => {
                tracing::warn!(checkpoint, error = %e, "policies could not be loaded");
                return Err(Self::unavailable("the policies could not be loaded".into()));
            }
        };
        if !facts.access_enforced() && policies.iter().any(|p| p.per_access()) {
            return Err(Violations::one(Self::violation(
                PolicyCodes::POLICY_PHASE_UNENFORCED,
                "the data plane of this transfer does not enforce the policy at each access",
            )));
        }
        let now = Utc::now();
        let mut cx = EvalContextBuilder::new(now);
        if let Some(horizon) = self.horizon.filter(|_| phase.spans_time()) {
            cx.until(now + horizon);
        }
        facts.context(&mut cx);
        self.credentials.fill(&mut cx).await;
        let request = DecisionRequest {
            phase,
            family: PolicyFamily::Contract,
            action: phase.action().to_string(),
            policies,
            context: cx.build(),
        };
        let decision = self.pdp.decide(&request).await;
        tracing::info!(
            checkpoint,
            phase = ?phase,
            effect = ?decision.effect,
            values = ?decision.values,
            pending = ?decision.pending,
            unknown = ?decision.unknown,
            commitments = ?decision.commitments,
            "policy decision"
        );
        if decision.is_permit() {
            return Ok(());
        }
        let mut violations = Violations::new();
        for reason in &decision.reasons {
            violations.push(Self::violation(PolicyCodes::POLICY_DENIED, &reason.message));
        }
        if violations.is_empty() {
            violations.push(Self::violation(
                PolicyCodes::POLICY_DENIED,
                "denied by policy",
            ));
        }
        Err(violations)
    }
}
