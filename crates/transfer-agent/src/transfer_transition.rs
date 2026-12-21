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

/// Control-plane data transfer state transition payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferTransitionPayload {
    /// Specific transition segment (`requested`, `started`, `suspended`, `completed`, `terminated`, `updated`).
    pub transition: String,
    pub transfer_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_id: Option<String>,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_type: Option<String>,
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter_party_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol_event: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_reason: Option<String>,
}

impl EventPayloadTrait for TransferTransitionPayload {
    const TOPIC: &'static str = "transfers:updated";
    const PAYLOAD_TYPE: &'static str = "dataspace.transfer_transition.v1";
    const CATEGORY: EventCategory = EventCategory::AuditLifecycle;
    const CRATE_NAME: &'static str = "transfer_agent";

    fn topic(&self) -> Topic {
        Topic::new(format!("transfers:{}", self.transition))
            .unwrap_or_else(|_| Topic::new(Self::TOPIC).expect("valid static transfer topic"))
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
            "requested" | "suspended" => EventOutcome::Pending,
            _ => EventOutcome::Success,
        })
    }

    fn subject(&self) -> Option<EntityRef> {
        let mut reference = EntityRef::new("transfer_process", &self.transfer_id);
        if let Some(agreement_id) = &self.agreement_id {
            reference = reference.with_parent(agreement_id);
        }
        Some(reference)
    }

    fn flow_refs(&self) -> FlowRefs {
        FlowRefs {
            agreement_id: self.agreement_id.clone(),
            transfer_id: Some(self.transfer_id.clone()),
            dataset_id: self.dataset_id.clone(),
            peer_id: self.counter_party_id.clone(),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.transfer_id.clone())
    }
}
