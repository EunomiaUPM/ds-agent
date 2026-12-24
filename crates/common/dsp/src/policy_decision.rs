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

//! The event of a policy decision, which the connector and the dataplane emit.

use events::{EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity, FlowRefs};
use serde::{Deserialize, Serialize};

/// Usage-control PDP authorization result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyDecisionOutcome {
    Permit,
    Deny,
}

/// Usage-control policy decision point evaluation audit payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDecisionPayload {
    pub decision: PolicyDecisionOutcome,
    /// Enforcement point (`catalog`, `negotiation`, `transfer`, `dataplane_http`, `dataplane_kafka`).
    pub enforcement_point: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_id: Option<String>,
    #[serde(default)]
    pub obligations_triggered: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl EventPayloadTrait for PolicyDecisionPayload {
    const TOPIC: &'static str = "usage_control:pdp:evaluated";
    const PAYLOAD_TYPE: &'static str = "usage_control.decision.v1";
    const CATEGORY: EventCategory = EventCategory::UsageControl;
    const CRATE_NAME: &'static str = "usage_control";

    fn severity(&self) -> EventSeverity {
        match self.decision {
            PolicyDecisionOutcome::Permit => EventSeverity::Info,
            PolicyDecisionOutcome::Deny => EventSeverity::Warn,
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(match self.decision {
            PolicyDecisionOutcome::Permit => EventOutcome::Success,
            PolicyDecisionOutcome::Deny => EventOutcome::Denied,
        })
    }

    fn subject(&self) -> Option<EntityRef> {
        if let Some(transfer_id) = &self.transfer_id {
            return Some(EntityRef::new("transfer_process", transfer_id));
        }
        if let Some(agreement_id) = &self.agreement_id {
            return Some(EntityRef::new("agreement", agreement_id));
        }
        self.policy_id
            .as_deref()
            .map(|id| EntityRef::new("policy", id))
    }

    fn flow_refs(&self) -> FlowRefs {
        FlowRefs {
            agreement_id: self.agreement_id.clone(),
            transfer_id: self.transfer_id.clone(),
            dataset_id: self.dataset_id.clone(),
            peer_id: self.peer_id.clone(),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        self.transfer_id
            .clone()
            .or_else(|| self.agreement_id.clone())
            .or_else(|| self.policy_id.clone())
    }
}
