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

use events::{EntityRef, EventCategory, EventPayloadTrait, FlowRefs, Topic};
use serde::{Deserialize, Serialize};

/// Agreement lifecycle event carrying policy integrity metadata for downstream usage control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgreementLifecyclePayload {
    pub action: String,
    pub agreement_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub negotiation_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consumer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_digest: Option<String>,
    pub state: String,
}

impl EventPayloadTrait for AgreementLifecyclePayload {
    const TOPIC: &'static str = "agreements:updated";
    const PAYLOAD_TYPE: &'static str = "dataspace.agreement_lifecycle.v1";
    const CATEGORY: EventCategory = EventCategory::AuditLifecycle;
    const CRATE_NAME: &'static str = "negotiation_agent";

    fn topic(&self) -> Topic {
        Topic::new(format!("agreements:{}", self.action))
            .unwrap_or_else(|_| Topic::new(Self::TOPIC).expect("valid static agreement topic"))
    }

    fn subject(&self) -> Option<EntityRef> {
        let mut reference = EntityRef::new("agreement", &self.agreement_id);
        if let Some(negotiation_id) = &self.negotiation_id {
            reference = reference.with_parent(negotiation_id);
        }
        Some(reference)
    }

    fn flow_refs(&self) -> FlowRefs {
        FlowRefs {
            agreement_id: Some(self.agreement_id.clone()),
            negotiation_id: self.negotiation_id.clone(),
            dataset_id: self.dataset_id.clone(),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.agreement_id.clone())
    }
}
