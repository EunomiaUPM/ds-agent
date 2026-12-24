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

use events::{
    EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity, FlowRefs, Topic,
};
use serde::{Deserialize, Serialize};

/// Semantic contract negotiation state transition payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NegotiationTransitionPayload {
    /// Specific transition segment (`requested`, `offered`, `accepted`, `agreed`, `verified`, `finalized`, `terminated`, `updated`).
    pub transition: String,
    pub negotiation_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_id: Option<String>,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_state: Option<String>,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_party_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_party_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol_event: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_reason: Option<String>,
}

impl EventPayloadTrait for NegotiationTransitionPayload {
    const TOPIC: &'static str = "negotiations:updated";
    const PAYLOAD_TYPE: &'static str = "dataspace.negotiation_transition.v1";
    const CATEGORY: EventCategory = EventCategory::AuditLifecycle;
    const CRATE_NAME: &'static str = "negotiation_agent";

    fn topic(&self) -> Topic {
        Topic::new(format!("negotiations:{}", self.transition))
            .unwrap_or_else(|_| Topic::new(Self::TOPIC).expect("valid static negotiation topic"))
    }

    fn severity(&self) -> EventSeverity {
        if self.transition == "terminated" || self.error_reason.is_some() {
            EventSeverity::Warn
        } else {
            EventSeverity::Info
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(match self.transition.as_str() {
            "terminated" if self.error_reason.is_some() => EventOutcome::Failed,
            "terminated" => EventOutcome::Denied,
            "requested" | "offered" => EventOutcome::Pending,
            _ => EventOutcome::Success,
        })
    }

    fn subject(&self) -> Option<EntityRef> {
        let mut reference = EntityRef::new("negotiation_process", &self.negotiation_id);
        if let Some(agreement_id) = &self.agreement_id {
            reference = reference.with_parent(agreement_id);
        }
        Some(reference)
    }

    fn flow_refs(&self) -> FlowRefs {
        FlowRefs {
            agreement_id: self.agreement_id.clone(),
            negotiation_id: Some(self.negotiation_id.clone()),
            dataset_id: self.dataset_id.clone(),
            peer_id: self.counter_party_id.clone(),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.negotiation_id.clone())
    }
}
