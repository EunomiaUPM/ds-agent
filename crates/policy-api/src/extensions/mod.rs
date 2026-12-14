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

//! The three policy points: operators, left operands and actions. Each piece registers itself
//! with its tag; the boot freezes the three tables once.

pub mod action;
pub mod left_operand;
pub mod operator;
pub mod tables;

pub use action::{ActionDecl, ActionTrait, ACTIONS};
pub use left_operand::{LeftOperandDecl, LeftOperandTrait, LEFT_OPERANDS};
pub use operator::{OperatorDecl, OperatorTrait, OPERATORS};
pub use tables::PolicyExtensions;
