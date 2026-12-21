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
    DeliveryClass, EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity,
    FlowRefs, Topic,
};
use serde::{Deserialize, Serialize};

/// High-frequency dataplane data access / proxy / relay telemetry record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataAccessPayload {
    pub allowed: bool,
    pub transfer_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agreement_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataset_id: Option<String>,
    /// Channel (`http_proxy` or `kafka_relay`).
    pub channel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_code: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes_transferred: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub denial_reason: Option<String>,
}

impl EventPayloadTrait for DataAccessPayload {
    const TOPIC: &'static str = "dataplane:data:accessed";
    const PAYLOAD_TYPE: &'static str = "dataplane.data_access.v1";
    const CATEGORY: EventCategory = EventCategory::DataAccess;
    const CRATE_NAME: &'static str = "dataplane";

    fn topic(&self) -> Topic {
        let name = if self.allowed {
            "dataplane:data:accessed"
        } else {
            "dataplane:data:rejected"
        };
        Topic::new(name).expect("valid static data access topic")
    }

    fn delivery_class(&self) -> DeliveryClass {
        DeliveryClass::TelemetryStream
    }

    fn severity(&self) -> EventSeverity {
        if self.allowed {
            EventSeverity::Info
        } else {
            EventSeverity::Warn
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(if self.allowed {
            EventOutcome::Success
        } else {
            EventOutcome::Denied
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
            peer_id: self.peer_id.clone(),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.transfer_id.clone())
    }
}
