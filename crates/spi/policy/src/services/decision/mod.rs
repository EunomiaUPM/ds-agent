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

//! The decision point: compiled policies and a context in, a decision out. Never an error.

use std::sync::Arc;

use crate::compiled::CompiledPolicy;
use crate::entities::{Decision, EvalContext, PolicyFamily, PolicyPhase};

/// What to decide: the action of the phase under every policy, combined with AND.
pub struct DecisionRequest {
    pub phase: PolicyPhase,
    pub family: PolicyFamily,
    pub action: String,
    pub policies: Vec<Arc<CompiledPolicy>>,
    pub context: EvalContext,
}

impl DecisionRequest {
    /// A contract may leave terms for a later phase; governance is never asked again, so a term
    /// it cannot measure denies.
    pub fn allows_pending(&self) -> bool {
        self.family == PolicyFamily::Contract && self.phase.allows_pending()
    }
}

/// Decides; an unknown value at the root is Deny, never an error.
#[mockall::automock]
#[async_trait::async_trait]
pub trait PolicyDecisionPointTrait: Send + Sync {
    async fn decide(&self, request: &DecisionRequest) -> Decision;
}
