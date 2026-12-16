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

//! What a checkpoint already knows when it asks for a decision; the engine never fetches more.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ymir_core::errors::{Errors, Outcome};

/// A part of the context; a left operand needs some, a phase provides some.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum ContextPart {
    Clock,
    Peer,
    Grant,
    Offer,
    Agreement,
    Request,
    Usage,
    /// The types of the credentials auth has verified for the peer and still hold.
    Credentials,
    /// What those credentials say, beyond their types.
    Claims,
    /// The data space the request comes from.
    Dataspace,
}

impl ContextPart {
    /// Why no checkpoint of this connector can fill it yet, for the parts that wait on others.
    pub fn pending_reason(self) -> Option<&'static str> {
        match self {
            Self::Credentials => Some("auth does not report the peer's verified credentials yet"),
            Self::Claims => Some("auth does not report what the peer's credentials say yet"),
            Self::Dataspace => Some("requests do not say their data space yet"),
            _ => None,
        }
    }
}

/// A credential auth has verified for a participant and that still holds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct VerifiedCredential {
    /// Its types as policies write them (`gx:LegalParticipant`).
    pub types: Vec<String>,
    /// The credential itself, `credentialSubject` included; none if auth only reports types.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claims: Option<serde_json::Value>,
}

impl VerifiedCredential {
    /// One whose type is all that is known.
    pub fn of_type(name: impl Into<String>) -> Self {
        Self {
            types: vec![name.into()],
            claims: None,
        }
    }
}

/// What is known of the credentials a participant holds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum HeldCredentials {
    /// Those verified for it that still hold; none held is an empty list.
    Verified(Vec<VerifiedCredential>),
    /// Their source failed: a term that reads them is unknown, which denies.
    Unknown,
}

/// Who asks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeerContext {
    pub id: String,
    /// The data space it asks from; none until auth or DSP carries it (T6).
    pub dataspace: Option<String>,
}

/// The agreement being exercised.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgreementContext {
    pub id: String,
    pub assigner: String,
    pub assignee: String,
    pub signed_at: Option<DateTime<Utc>>,
    /// The instant it stops holding, fixed at signing.
    pub valid_until: Option<DateTime<Utc>>,
    /// Whether it still holds; an ended agreement permits nothing.
    pub active: bool,
}

impl AgreementContext {
    /// Active and, if it has one, before the end of its window.
    pub fn holds_at(&self, now: DateTime<Utc>) -> bool {
        self.active && self.valid_until.is_none_or(|until| now < until)
    }
}

/// The data request in course at the dataplane.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RequestContext {
    pub method: String,
}

/// The uses of the agreement so far, before this one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct UsageContext {
    pub count: u64,
}

/// The facts of one evaluation.
#[derive(Debug, Clone)]
pub struct EvalContext {
    now: DateTime<Utc>,
    /// The last instant the decision speaks for, when it is taken ahead of the use.
    until: Option<DateTime<Utc>>,
    peer: Option<PeerContext>,
    grant: Option<serde_json::Value>,
    credentials: Option<HeldCredentials>,
    agreement: Option<AgreementContext>,
    request: Option<RequestContext>,
    usage: Option<UsageContext>,
}

impl EvalContext {
    pub fn has(&self, part: ContextPart) -> bool {
        match part {
            ContextPart::Clock => true,
            ContextPart::Peer => self.peer.is_some(),
            ContextPart::Grant => self.grant.is_some(),
            ContextPart::Agreement => self.agreement.is_some(),
            ContextPart::Request => self.request.is_some(),
            ContextPart::Usage => self.usage.is_some(),
            ContextPart::Offer => false,
            ContextPart::Credentials | ContextPart::Claims => self.credentials.is_some(),
            ContextPart::Dataspace => self.peer.as_ref().is_some_and(|p| p.dataspace.is_some()),
        }
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.now
    }

    pub fn until(&self) -> Option<DateTime<Utc>> {
        self.until
    }

    pub fn peer(&self) -> Outcome<&PeerContext> {
        self.peer.as_ref().ok_or_else(|| Self::missing("peer"))
    }

    pub fn grant(&self) -> Outcome<&serde_json::Value> {
        self.grant.as_ref().ok_or_else(|| Self::missing("grant"))
    }

    /// The peer's verified credentials; none held is an empty list, not a missing part.
    pub fn credentials(&self) -> Outcome<&[VerifiedCredential]> {
        match &self.credentials {
            Some(HeldCredentials::Verified(held)) => Ok(held),
            Some(HeldCredentials::Unknown) => {
                Err(Errors::crazy("the peer's credentials could not be asked"))
            }
            None => Err(Self::missing("credentials")),
        }
    }

    /// The types of those credentials.
    pub fn credential_types(&self) -> Outcome<Vec<String>> {
        Ok(self
            .credentials()?
            .iter()
            .flat_map(|c| c.types.iter().cloned())
            .collect())
    }

    pub fn agreement(&self) -> Outcome<&AgreementContext> {
        self.agreement
            .as_ref()
            .ok_or_else(|| Self::missing("agreement"))
    }

    pub fn request(&self) -> Outcome<&RequestContext> {
        self.request
            .as_ref()
            .ok_or_else(|| Self::missing("request"))
    }

    pub fn usage(&self) -> Outcome<&UsageContext> {
        self.usage.as_ref().ok_or_else(|| Self::missing("usage"))
    }

    /// Only the parts in \`needs\`, as JSON, for a piece that runs elsewhere; the clock always.
    pub fn parts(&self, needs: &[ContextPart]) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        out.insert("now".into(), serde_json::json!(self.now));
        for part in needs {
            let (name, value) = match part {
                ContextPart::Clock | ContextPart::Offer => continue,
                ContextPart::Peer => ("peer", serde_json::to_value(&self.peer)),
                ContextPart::Grant => ("grant", Ok(serde_json::json!(self.grant))),
                ContextPart::Agreement => ("agreement", serde_json::to_value(&self.agreement)),
                ContextPart::Request => ("request", serde_json::to_value(&self.request)),
                ContextPart::Usage => ("usage", serde_json::to_value(self.usage)),
                ContextPart::Credentials => (
                    "credentials",
                    serde_json::to_value(self.credential_types().ok()),
                ),
                ContextPart::Claims => ("claims", serde_json::to_value(self.credentials().ok())),
                ContextPart::Dataspace => (
                    "dataspace",
                    serde_json::to_value(self.peer.as_ref().and_then(|p| p.dataspace.as_ref())),
                ),
            };
            out.insert(name.into(), value.unwrap_or_default());
        }
        serde_json::Value::Object(out)
    }

    fn missing(part: &str) -> Errors {
        Errors::crazy(format!("the context of this checkpoint has no {part}"))
    }
}

/// Filled by the checkpoint's subject; the clock is set when it is created.
pub struct EvalContextBuilder {
    cx: EvalContext,
}

impl EvalContextBuilder {
    pub fn new(now: DateTime<Utc>) -> Self {
        Self {
            cx: EvalContext {
                now,
                until: None,
                peer: None,
                grant: None,
                credentials: None,
                agreement: None,
                request: None,
                usage: None,
            },
        }
    }

    pub fn until(&mut self, until: DateTime<Utc>) -> &mut Self {
        self.cx.until = Some(until);
        self
    }

    pub fn peer(&mut self, peer: PeerContext) -> &mut Self {
        self.cx.peer = Some(peer);
        self
    }

    pub fn grant(&mut self, grant: serde_json::Value) -> &mut Self {
        self.cx.grant = Some(grant);
        self
    }

    pub fn credentials(&mut self, held: Vec<VerifiedCredential>) -> &mut Self {
        self.held(HeldCredentials::Verified(held))
    }

    pub fn held(&mut self, credentials: HeldCredentials) -> &mut Self {
        self.cx.credentials = Some(credentials);
        self
    }

    /// Who asks, once the subject said it.
    pub fn peer_id(&self) -> Option<&str> {
        self.cx.peer.as_ref().map(|p| p.id.as_str())
    }

    /// Whoever evaluates it, an agreement is exercised by its assignee: the peer from here on.
    pub fn agreement(&mut self, agreement: AgreementContext) -> &mut Self {
        self.cx.peer = Some(PeerContext {
            id: agreement.assignee.clone(),
            dataspace: None,
        });
        self.cx.agreement = Some(agreement);
        self
    }

    pub fn request(&mut self, request: RequestContext) -> &mut Self {
        self.cx.request = Some(request);
        self
    }

    pub fn usage(&mut self, usage: UsageContext) -> &mut Self {
        self.cx.usage = Some(usage);
        self
    }

    pub fn build(self) -> EvalContext {
        self.cx
    }
}
