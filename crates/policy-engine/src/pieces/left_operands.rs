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

//! Core left operands: the current instant and the time elapsed since the agreement.

use chrono::{DateTime, TimeDelta, Utc};
use policy_api::entities::EvalContext;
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
