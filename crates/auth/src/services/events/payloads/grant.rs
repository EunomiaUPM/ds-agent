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

//! GNAP grant lifecycle: the `identity.grant.v1` payload, never its tokens.

use chrono::{DateTime, Utc};
use events::{
    EntityRef, EventCategory, EventOutcome, EventPayloadTrait, EventSeverity, FlowRefs, Topic,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Direction of a GNAP identity grant relative to the emitting participant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantDirection {
    Received,
    Requested,
}

/// Lifecycle transition of a GNAP identity grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GrantAction {
    Created,
    Approved,
    Finalized,
    Rejected,
    Revoked,
    Updated,
}

impl GrantAction {
    /// Emitted event topic for this grant lifecycle action.
    pub fn topic(&self) -> &'static str {
        match self {
            Self::Created => "grants:created",
            Self::Approved => "grants:approved",
            Self::Finalized => "grants:finalized",
            Self::Rejected => "grants:rejected",
            Self::Revoked => "grants:revoked",
            Self::Updated => "grants:updated",
        }
    }
}

/// Redacted GNAP grant lifecycle payload shared by Heimdall and consumer/provider `auth`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityGrantPayload {
    pub action: GrantAction,
    pub grant_id: String,
    pub direction: GrantDirection,
    pub kind: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_participant_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_participant_nick: Option<String>,
    #[serde(default)]
    pub vc_types: Vec<String>,
    /// Short SHA-256 fingerprint (`sha256:xxxxxxxxxxxx`) when an access token is issued; never raw.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl IdentityGrantPayload {
    /// Computes a short non-reversible SHA-256 prefix for correlation without leaking tokens.
    pub fn fingerprint_token(token: &str) -> String {
        let digest = Sha256::digest(token.as_bytes());
        let prefix: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        format!("sha256:{prefix}")
    }
}

impl EventPayloadTrait for IdentityGrantPayload {
    const TOPIC: &'static str = "grants:updated";
    const PAYLOAD_TYPE: &'static str = "identity.grant.v1";
    const CATEGORY: EventCategory = EventCategory::AuditLifecycle;
    const CRATE_NAME: &'static str = "identity";

    fn topic(&self) -> Topic {
        Topic::new(self.action.topic()).expect("valid static grant topic")
    }

    fn severity(&self) -> EventSeverity {
        match self.action {
            GrantAction::Rejected | GrantAction::Revoked => EventSeverity::Warn,
            _ => EventSeverity::Info,
        }
    }

    fn outcome(&self) -> Option<EventOutcome> {
        Some(match self.action {
            GrantAction::Rejected => EventOutcome::Denied,
            GrantAction::Created => EventOutcome::Pending,
            _ => EventOutcome::Success,
        })
    }

    fn subject(&self) -> Option<EntityRef> {
        Some(EntityRef::new("grant", &self.grant_id))
    }

    fn flow_refs(&self) -> FlowRefs {
        FlowRefs {
            grant_id: Some(self.grant_id.clone()),
            peer_id: self.peer_participant_id.clone(),
            ..FlowRefs::default()
        }
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.grant_id.clone())
    }
}
