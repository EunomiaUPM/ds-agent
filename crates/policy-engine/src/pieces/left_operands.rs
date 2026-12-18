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

//! Core left operands: evaluation clock, agreement window/activity, usage count, peer DID,
//! verified credential types, and originating dataspace.

use chrono::{DateTime, TimeDelta, Utc};
use policy_api::entities::{Concept, EvalContext, Value};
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

/// The credential types auth verified for the peer, as a set: `eq` holds if one of them is.
#[derive(Default)]
pub struct CredentialTypeOperand;

#[left_operand("eunomia:credentialType", kind = Concept, needs = [Credentials])]
impl LeftOperandTrait for CredentialTypeOperand {
    async fn value(&self, cx: &EvalContext) -> Outcome<Value> {
        let held = cx.credential_types()?.into_iter().map(Value::Concept);
        Ok(Value::List(held.collect()))
    }

    fn measures_set(&self) -> bool {
        true
    }
}

/// The data space the request comes from; unknown until the grant or the message carries it.
#[derive(Default)]
pub struct DataspaceOperand;

#[left_operand("eunomia:dataspace", needs = [Dataspace])]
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

/// 1-based execution count of the agreement including the current access (`1` on the first use).
#[derive(Default)]
pub struct CountOperand;

#[left_operand("odrl:count", needs = [Usage])]
impl LeftOperandTrait for CountOperand {
    type Value = u64;

    async fn value(&self, cx: &EvalContext) -> Outcome<u64> {
        Ok(cx.usage()?.count)
    }
}

/// Whether the agreement is still active and inside its window, by this replica's clock.
#[derive(Default)]
pub struct AgreementActiveOperand;

#[left_operand("eunomia:agreementActive", needs = [Clock, Agreement])]
impl LeftOperandTrait for AgreementActiveOperand {
    type Value = bool;

    async fn value(&self, cx: &EvalContext) -> Outcome<bool> {
        Ok(cx.agreement()?.holds_at(cx.now()))
    }
}
