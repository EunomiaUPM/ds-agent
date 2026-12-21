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

//! The contract of policies: what an agent needs to use them and what another engine would need
//! to replace ours. Types, ODRL subset, compiler, extension points, ports and the flow stage.
//!
//! An `OdrlPolicy` is read from JSON-LD, [`compiled::PolicyCompiler`] turns it into the only form
//! an engine evaluates ([`compiled::CompiledPolicy`]), and a checkpoint asks the
//! [`services::decision::PolicyDecisionPointTrait`] through [`checkpoint::PolicyStage`].

// The tags name this crate as `::policy_api`, also from inside it.
extern crate self as policy_api;

mod agreement_limits;
pub mod checkpoint;
pub mod compiled;
pub mod entities;
pub mod extensions;
pub mod odrl;
pub mod services;
pub mod setup;

pub use agreement_limits::AgreementLimits;

/// The tags of the policy points.
pub use extensions_macros::{action, constraint_form, left_operand, operator};

/// What the tags expand to; not for direct use.
#[doc(hidden)]
pub mod __private {
    pub use async_trait::async_trait;
    pub use common::extensions::NativeDecl;
    pub use linkme;
    pub use serde_json;
    pub use ymir_core::errors::Errors;
}
