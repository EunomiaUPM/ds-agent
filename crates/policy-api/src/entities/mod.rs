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

//! The vocabulary of a decision: values and their kinds, four-valued truth, the decision, the
//! families and capabilities, the phase, what is governed, the evaluation context, the violation codes and the admitted terms.

pub mod codes;
pub mod context;
pub mod decision;
pub mod family;
pub mod group;
pub mod phase;
pub mod target;
pub mod truth;
pub mod value;
pub mod vocabulary;

pub use context::{
    AgreementContext, ContextPart, EvalContext, EvalContextBuilder, HeldCredentials, PeerContext,
    UsageContext, VerifiedCredential,
};
pub use decision::{Decision, Effect, Reason};
pub use family::{Capability, PolicyFamily};
pub use group::{
    CompiledPolicyGroup, CompiledPolicyItem, NewCompiledPolicyGroup, PolicyGroupStatus,
    UseReservationOutcome,
};
pub use phase::PolicyPhase;
pub use target::PolicyTarget;
pub use truth::Truth;
pub use value::{Concept, PolicyValueTrait, TypedValue, Value, ValueKind, ValueKinds};
pub use vocabulary::{Enforcement, TermKind, Vocabulary, VocabularyTerm};
