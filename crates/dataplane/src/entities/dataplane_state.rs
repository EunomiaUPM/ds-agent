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

use events::{EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity, FlowRefs};
use serde::{Deserialize, Serialize};

/// Dataplane execution state transition (replaces isolated `transfer_events` table writes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataplaneStatePayload {
    pub transfer_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_id: Option<String>,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_state: Option<String>,
    pub transfer_type: String,
    pub direction: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_reason: Option<String>,
}

impl EventPayloadTrait for DataplaneStatePayload {
    const TOPIC: &'static str = "dataplane:transfer:state_changed";
    const PAYLOAD_TYPE: &'static str = "dataplane.transfer_state.v1";
    const CATEGORY: EventCategory = EventCategory::AuditLifecycle;
    const CRATE_NAME: &'static str = "dataplane";

    fn severity(&self) -> EventSeverity {
        if self.error_reason.is_some() {
            EventSeverity::Error
        } else {
            EventSeverity::Info
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(if self.error_reason.is_some() {
            EventOutcome::Failed
        } else {
            EventOutcome::Success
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
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.transfer_id.clone())
    }
}
