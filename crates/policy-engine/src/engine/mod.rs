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

//! The engine and its evaluation of one request.

mod evaluation;

use std::sync::Arc;

use policy_api::entities::{Decision, Effect, Reason};
use policy_api::extensions::PolicyExtensions;
use policy_api::services::decision::{DecisionRequest, PolicyDecisionPointTrait};

use crate::engine::evaluation::Evaluation;

/// Decides on the frozen tables; holds nothing per request.
pub struct PolicyEngine {
    extensions: Arc<PolicyExtensions>,
}

impl PolicyEngine {
    pub fn new(extensions: Arc<PolicyExtensions>) -> Self {
        Self { extensions }
    }
}

#[async_trait::async_trait]
impl PolicyDecisionPointTrait for PolicyEngine {
    /// Every policy must permit; no policy at all denies.
    async fn decide(&self, request: &DecisionRequest) -> Decision {
        if request.policies.is_empty() {
            return Decision::deny(vec![Reason {
                policy: String::new(),
                message: "no policy governs this request".into(),
            }]);
        }
        let mut evaluation = Evaluation::new(&self.extensions, request);
        let mut reasons = Vec::new();
        for policy in &request.policies {
            if let Some(reason) = evaluation.policy(policy).await {
                reasons.push(reason);
            }
        }
        let effect = if reasons.is_empty() {
            Effect::Permit
        } else {
            Effect::Deny
        };
        evaluation.into_decision(effect, reasons)
    }
}
