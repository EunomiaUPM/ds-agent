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
//! read with its kind. [`PolicyCompiler`] is the only way to build one.

pub mod cache;
mod coherence;
pub mod compiler;
pub mod governance;
pub mod policy;

pub use cache::{CacheKey, CompiledCache};
pub use compiler::PolicyCompiler;
pub use governance::CompiledGovernance;
pub use policy::{
    Commitment, CommitmentKind, CompiledConstraint, CompiledPolicy, CompiledRule, CustomEnginePlan,
    DEFAULT_POLICY_ENGINE_ID, MeasureSource,
};
