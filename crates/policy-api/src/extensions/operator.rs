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

//! `policy.operator`: how a measured value compares with the one the policy states.

use common::extensions::linkme::distributed_slice;
use common::extensions::NativeDecl;

use crate::entities::{Truth, Value, ValueKinds};

/// An operator such as `odrl:lt`; tag its impl with `#[operator("odrl:lt", accepts = Ordered)]`.
pub trait OperatorTrait: Send + Sync {
    /// The kinds of left operand it can compare; checked when a policy is compiled.
    fn accepts(&self) -> ValueKinds;

    /// `left` as measured against `right` as written; what cannot be compared is unknown.
    fn compare(&self, left: &Value, right: &Value) -> Truth;
}

pub type OperatorDecl = NativeDecl<dyn OperatorTrait>;

#[distributed_slice]
pub static OPERATORS: [OperatorDecl];
