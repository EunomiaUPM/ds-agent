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

//! Governance compiled: the capabilities a resource grants and on which conditions. A separate
//! type from contracts, so a store or a stage can never take one for the other.

use std::sync::Arc;

use common_access::facades::catalog::Capability;
use serde::{Deserialize, Serialize};

use crate::compiled::policy::CompiledPolicy;
use crate::entities::{EvalContext, PolicyFamily, PolicyPhase};
use crate::services::decision::DecisionRequest;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledGovernance {
    pub(crate) resource: String,
    /// The grants as rules the engine evaluates: one permission per granted capability.
    pub(crate) rules: Arc<CompiledPolicy>,
}

impl CompiledGovernance {
    pub fn resource(&self) -> &str {
        &self.resource
    }

    /// What the engine decides for `capability` over a chain of policies (all must grant it).
    pub fn request(
        chain: &[Arc<CompiledGovernance>],
        capability: Capability,
        context: EvalContext,
    ) -> DecisionRequest {
        let phase = match capability {
            Capability::Discover => PolicyPhase::CatalogDiscovery,
            Capability::Negotiate => PolicyPhase::ContractNegotiation,
        };
        DecisionRequest {
            phase,
            family: PolicyFamily::Governance,
            action: capability.key().to_string(),
            policies: chain.iter().map(|g| g.rules.clone()).collect(),
            context,
        }
    }
}
