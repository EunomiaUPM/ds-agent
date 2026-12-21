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

//! Credential issuance lifecycle: the `identity.credential_issuance.v1` payload.

use events::{
    EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity, FlowRefs, Topic,
};
use serde::{Deserialize, Serialize};

/// Lifecycle transition of OID4VCI credential issuance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssuanceAction {
    Initiated,
    Issued,
    Failed,
    Updated,
}

impl IssuanceAction {
    /// Emitted event topic for this issuance step.
    pub fn topic(&self) -> &'static str {
        match self {
            Self::Initiated => "issuances:initiated",
            Self::Issued => "issuances:issued",
            Self::Failed => "issuances:failed",
            Self::Updated => "issuances:updated",
        }
    }
}

/// Verifiable Credential issuance attestation payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialIssuancePayload {
    pub action: IssuanceAction,
    pub grant_id: String,
    pub credential_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issuer_did: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holder_did: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_name: Option<String>,
    #[serde(default)]
    pub vc_types: Vec<String>,
    pub issued: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
}

impl EventPayloadTrait for CredentialIssuancePayload {
    const TOPIC: &'static str = "issuances:updated";
    const PAYLOAD_TYPE: &'static str = "identity.credential_issuance.v1";
    const CATEGORY: EventCategory = EventCategory::Attestation;
    const CRATE_NAME: &'static str = "identity";

    fn topic(&self) -> Topic {
        Topic::new(self.action.topic()).expect("valid static issuance topic")
    }

    fn severity(&self) -> EventSeverity {
        match self.action {
            IssuanceAction::Failed => EventSeverity::Error,
            _ => EventSeverity::Info,
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(match self.action {
            IssuanceAction::Failed => EventOutcome::Failed,
            IssuanceAction::Initiated => EventOutcome::Pending,
            IssuanceAction::Issued | IssuanceAction::Updated => EventOutcome::Success,
        })
    }

    fn subject(&self) -> Option<EntityRef> {
        Some(EntityRef::new("issuance", &self.credential_id).with_parent(&self.grant_id))
    }

    fn flow_refs(&self) -> FlowRefs {
        FlowRefs {
            grant_id: Some(self.grant_id.clone()),
            peer_id: self.holder_did.clone().or_else(|| self.issuer_did.clone()),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.grant_id.clone())
    }
}
