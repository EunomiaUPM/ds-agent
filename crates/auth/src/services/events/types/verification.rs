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

//! Presentation verification lifecycle: the `identity.verification.v1` payload.

use events::{
    EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity, FlowRefs, Topic,
};
use serde::{Deserialize, Serialize};

/// Direction of an OID4VP / DID presentation verification flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationDirection {
    Incoming,
    Outgoing,
}

/// Lifecycle transition of a verifiable presentation verification challenge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationAction {
    Requested,
    Verified,
    Failed,
    Updated,
}

impl VerificationAction {
    /// Emitted event topic for this verification step.
    pub fn topic(&self) -> &'static str {
        match self {
            Self::Requested => "verifications:requested",
            Self::Verified => "verifications:verified",
            Self::Failed => "verifications:failed",
            Self::Updated => "verifications:updated",
        }
    }
}

/// Verifiable presentation attestation lifecycle payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationPayload {
    pub action: VerificationAction,
    pub grant_id: String,
    pub verification_id: String,
    pub direction: VerificationDirection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder_did: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verifier_did: Option<String>,
    #[serde(default)]
    pub vc_types: Vec<String>,
    #[serde(default)]
    pub presented_vc_ids: Vec<String>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

impl EventPayloadTrait for VerificationPayload {
    const TOPIC: &'static str = "verifications:updated";
    const PAYLOAD_TYPE: &'static str = "identity.verification.v1";
    const CATEGORY: EventCategory = EventCategory::Attestation;
    const CRATE_NAME: &'static str = "identity";

    fn topic(&self) -> Topic {
        Topic::new(self.action.topic()).expect("valid static verification topic")
    }

    fn severity(&self) -> EventSeverity {
        match self.action {
            VerificationAction::Failed => EventSeverity::Warn,
            _ => EventSeverity::Info,
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(match self.action {
            VerificationAction::Failed => EventOutcome::Failed,
            VerificationAction::Requested => EventOutcome::Pending,
            VerificationAction::Verified | VerificationAction::Updated => EventOutcome::Success,
        })
    }

    fn subject(&self) -> Option<EntityRef> {
        Some(EntityRef::new("verification", &self.verification_id).with_parent(&self.grant_id))
    }

    fn flow_refs(&self) -> FlowRefs {
        let peer_id = match self.direction {
            VerificationDirection::Incoming => self.holder_did.clone(),
            VerificationDirection::Outgoing => self.verifier_did.clone(),
        };
        FlowRefs {
            grant_id: Some(self.grant_id.clone()),
            peer_id,
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.grant_id.clone())
    }
}
