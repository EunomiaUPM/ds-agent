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

//! `policy.left_operand`: the pieces that measure. Together they are the PIP.

use common::extensions::linkme::distributed_slice;
use common::extensions::NativeDecl;
use ymir_core::errors::Outcome;

use crate::entities::{ContextPart, EvalContext, Value, ValueKind};

/// A left operand such as `odrl:dateTime`; tag its impl with `#[left_operand(..)]`, which fills
/// `kind` from `type Value` and `needs` from the tag.
#[async_trait::async_trait]
pub trait LeftOperandTrait: Send + Sync {
    fn kind(&self) -> ValueKind;

    /// The parts of the context it reads; without one of them the constraint is pending.
    fn needs(&self) -> &'static [ContextPart];

    /// An error makes the constraint unknown, which denies.
    async fn value(&self, cx: &EvalContext) -> Outcome<Value>;
}

pub type LeftOperandDecl = NativeDecl<dyn LeftOperandTrait>;

#[distributed_slice]
pub static LEFT_OPERANDS: [LeftOperandDecl];
