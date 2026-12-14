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
use serde::Serialize;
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
}

/// Who asks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PeerContext {
    pub id: String,
}

/// The agreement being exercised.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgreementContext {
    pub id: String,
    pub assigner: String,
    pub assignee: String,
    pub signed_at: Option<DateTime<Utc>>,
}

/// The facts of one evaluation.
#[derive(Debug, Clone)]
pub struct EvalContext {
    now: DateTime<Utc>,
    peer: Option<PeerContext>,
    grant: Option<serde_json::Value>,
    agreement: Option<AgreementContext>,
}

impl EvalContext {
    pub fn has(&self, part: ContextPart) -> bool {
        match part {
            ContextPart::Clock => true,
            ContextPart::Peer => self.peer.is_some(),
            ContextPart::Grant => self.grant.is_some(),
            ContextPart::Agreement => self.agreement.is_some(),
            ContextPart::Offer | ContextPart::Request | ContextPart::Usage => false,
        }
    }

    pub fn now(&self) -> DateTime<Utc> {
        self.now
    }

    pub fn peer(&self) -> Outcome<&PeerContext> {
        self.peer.as_ref().ok_or_else(|| Self::missing("peer"))
    }

    pub fn grant(&self) -> Outcome<&serde_json::Value> {
        self.grant.as_ref().ok_or_else(|| Self::missing("grant"))
    }

    pub fn agreement(&self) -> Outcome<&AgreementContext> {
        self.agreement
            .as_ref()
            .ok_or_else(|| Self::missing("agreement"))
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
                peer: None,
                grant: None,
                agreement: None,
            },
        }
    }

    pub fn peer(&mut self, peer: PeerContext) -> &mut Self {
        self.cx.peer = Some(peer);
        self
    }

    pub fn grant(&mut self, grant: serde_json::Value) -> &mut Self {
        self.cx.grant = Some(grant);
        self
    }

    pub fn agreement(&mut self, agreement: AgreementContext) -> &mut Self {
        self.cx.agreement = Some(agreement);
        self
    }

    pub fn build(self) -> EvalContext {
        self.cx
    }
}
