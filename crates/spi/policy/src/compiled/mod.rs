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

//! The only form a policy is evaluated in: every term resolved to its piece, every right operand
//! read with its kind. The compiler of `policy_core` builds the plans of the built-in engine;
//! another engine wraps its own with [`CompiledPolicy::for_engine`].

mod policy;

pub use policy::{
    Commitment, CommitmentKind, CompiledConstraint, CompiledPolicy, CompiledRule, CustomEnginePlan,
    MeasureSource, OdrlPlan, DEFAULT_POLICY_ENGINE_ID,
};
