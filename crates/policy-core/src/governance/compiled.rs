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

use catalog_api::Capability;
use serde::{Deserialize, Serialize};

use policy_spi::compiled::CompiledPolicy;
use policy_spi::entities::{EvalContext, PolicyFamily, PolicyPhase};
use policy_spi::services::decision::DecisionRequest;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledGovernance {
    resource: String,
    /// The grants as rules the engine evaluates: one permission per granted capability.
    rules: Arc<CompiledPolicy>,
}

impl CompiledGovernance {
    /// `rules` grant one permission per capability over `resource`.
    pub fn new(resource: impl Into<String>, rules: CompiledPolicy) -> Self {
        Self {
            resource: resource.into(),
            rules: Arc::new(rules),
        }
    }

    /// The capability asked at `phase`; only discovery and negotiation are governed.
    pub fn capability_at(phase: PolicyPhase) -> Option<Capability> {
        match phase {
            PolicyPhase::CatalogDiscovery => Some(Capability::Discover),
            PolicyPhase::ContractNegotiation => Some(Capability::Negotiate),
            _ => None,
        }
    }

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
