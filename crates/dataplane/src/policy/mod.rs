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

//! The dataplane's left operands: the uses so far, the method of the request and whether the
//! agreement still holds. They measure at `DataAccess`; elsewhere they are pending.

use policy_api::entities::EvalContext;
use policy_api::extensions::LeftOperandTrait;
use policy_api::left_operand;
use ymir_core::errors::Outcome;

/// Uses of the agreement before this one.
#[derive(Default)]
pub struct CountOperand;

#[left_operand("odrl:count", needs = [Usage])]
impl LeftOperandTrait for CountOperand {
    type Value = u64;

    async fn value(&self, cx: &EvalContext) -> Outcome<u64> {
        Ok(cx.usage()?.count)
    }
}

/// The HTTP method of the data request, upper case.
#[derive(Default)]
pub struct HttpMethodOperand;

#[left_operand("eunomia:httpMethod", needs = [Request])]
impl LeftOperandTrait for HttpMethodOperand {
    type Value = String;

    async fn value(&self, cx: &EvalContext) -> Outcome<String> {
        Ok(cx.request()?.method.to_ascii_uppercase())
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
