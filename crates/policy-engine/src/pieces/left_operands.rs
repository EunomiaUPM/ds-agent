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

//! Core left operands: the current instant, the time elapsed since the agreement, and who asks.

use chrono::{DateTime, TimeDelta, Utc};
use policy_api::entities::{Concept, EvalContext};
use policy_api::extensions::LeftOperandTrait;
use policy_api::left_operand;
use ymir_core::errors::{Errors, Outcome};

/// The instant of the evaluation.
#[derive(Default)]
pub struct DateTimeOperand;

#[left_operand("odrl:dateTime", needs = [Clock])]
impl LeftOperandTrait for DateTimeOperand {
    type Value = DateTime<Utc>;

    async fn value(&self, cx: &EvalContext) -> Outcome<DateTime<Utc>> {
        Ok(cx.now())
    }
}

/// Time elapsed since the agreement was signed.
#[derive(Default)]
pub struct SinceAgreement;

#[left_operand("eunomia:sinceAgreement", needs = [Clock, Agreement])]
impl LeftOperandTrait for SinceAgreement {
    type Value = TimeDelta;

    async fn value(&self, cx: &EvalContext) -> Outcome<TimeDelta> {
        let signed = cx
            .agreement()?
            .signed_at
            .ok_or_else(|| Errors::crazy("the agreement has no signing instant"))?;
        Ok(cx.now() - signed)
    }
}

/// The participant asking, by its identifier (a DID).
#[derive(Default)]
pub struct ParticipantOperand;

#[left_operand("eunomia:participant", needs = [Peer])]
impl LeftOperandTrait for ParticipantOperand {
    type Value = Concept;

    async fn value(&self, cx: &EvalContext) -> Outcome<Concept> {
        Ok(Concept(cx.peer()?.id.clone()))
    }
}

/// A credential type the peer holds; auth enforces it at grant time and does not tell us yet
/// which ones it verified (T2), so here it cannot be evaluated and the rule does not hold.
#[derive(Default)]
pub struct CredentialTypeOperand;

#[left_operand("eunomia:credentialType", needs = [Peer])]
impl LeftOperandTrait for CredentialTypeOperand {
    type Value = Concept;

    async fn value(&self, _cx: &EvalContext) -> Outcome<Concept> {
        Err(Errors::crazy("verified credentials are not known here yet"))
    }
}

/// The data space the request comes from; unknown until the grant or the message carries it.
#[derive(Default)]
pub struct DataspaceOperand;

#[left_operand("eunomia:dataspace", needs = [Peer])]
impl LeftOperandTrait for DataspaceOperand {
    type Value = Concept;

    async fn value(&self, cx: &EvalContext) -> Outcome<Concept> {
        cx.peer()?
            .dataspace
            .clone()
            .map(Concept)
            .ok_or_else(|| Errors::crazy("the request does not say its data space"))
    }
}
