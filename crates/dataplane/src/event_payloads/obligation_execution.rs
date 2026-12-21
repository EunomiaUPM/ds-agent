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

/// Usage-control obligation / WASM transformer execution audit payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObligationExecutionPayload {
    pub obligation_id: String,
    pub obligation_kind: String,
    pub enforcement_point: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transfer_id: Option<String>,
    pub succeeded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_reason: Option<String>,
}

impl EventPayloadTrait for ObligationExecutionPayload {
    const TOPIC: &'static str = "usage_control:obligation:executed";
    const PAYLOAD_TYPE: &'static str = "usage_control.obligation.v1";
    const CATEGORY: EventCategory = EventCategory::UsageControl;
    const CRATE_NAME: &'static str = "usage_control";

    fn severity(&self) -> EventSeverity {
        if self.succeeded {
            EventSeverity::Info
        } else {
            EventSeverity::Error
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(if self.succeeded {
            EventOutcome::Success
        } else {
            EventOutcome::Failed
        })
    }

    fn subject(&self) -> Option<EntityRef> {
        Some(EntityRef::new("obligation", &self.obligation_id))
    }

    fn flow_refs(&self) -> FlowRefs {
        FlowRefs {
            agreement_id: self.agreement_id.clone(),
            transfer_id: self.transfer_id.clone(),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        self.transfer_id
            .clone()
            .or_else(|| self.agreement_id.clone())
            .or_else(|| Some(self.obligation_id.clone()))
    }
}
