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

//! The event of a DSP message sent or received, which negotiation and transfer emit.

use events::{
    EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity, FlowRefs, Topic,
};
use serde::{Deserialize, Serialize};

/// Direction of a DSP or dataspace protocol exchange.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageDirection {
    Incoming,
    Outgoing,
}

/// DSP or inter-agent protocol message exchange metadata (without large full payloads).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolMessagePayload {
    pub direction: MessageDirection,
    pub protocol: String,
    pub message_type: String,
    pub process_kind: String,
    pub process_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_address: Option<String>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_reason: Option<String>,
}

impl EventPayloadTrait for ProtocolMessagePayload {
    const TOPIC: &'static str = "messages:exchanged";
    const PAYLOAD_TYPE: &'static str = "dataspace.protocol_message.v1";
    const CATEGORY: EventCategory = EventCategory::AuditLifecycle;
    const CRATE_NAME: &'static str = "dsp";

    fn topic(&self) -> Topic {
        let verb = match self.direction {
            MessageDirection::Incoming => "received",
            MessageDirection::Outgoing => "sent",
        };
        Topic::new(format!("{}_messages:{verb}", self.process_kind))
            .unwrap_or_else(|_| Topic::new(Self::TOPIC).expect("valid static message topic"))
    }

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
        Some(EntityRef::new(&self.process_kind, &self.process_id))
    }

    fn flow_refs(&self) -> FlowRefs {
        let mut refs = FlowRefs {
            peer_id: self.peer_id.clone(),
            ..FlowRefs::default()
        };
        if self.process_kind.contains("negotiation") {
            refs.negotiation_id = Some(self.process_id.clone());
        } else if self.process_kind.contains("transfer") {
            refs.transfer_id = Some(self.process_id.clone());
        }
        refs
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.process_id.clone())
    }
}
