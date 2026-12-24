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

//! What the agents use of policies. [`PolicyCompiler`] turns an `OdrlPolicy` into the only form an
//! engine evaluates, and a checkpoint asks the decision point through [`PolicyStage`].
//!
//! What a piece, an engine or a store implements is in `policy_spi`; nothing here is replaced.

mod agreement_limits;
mod checkpoint;
mod codes;
mod compiler;
mod credentials;
mod governance;
mod setup;
mod store;
mod target;
mod vocabulary;

pub use agreement_limits::AgreementLimits;
pub use checkpoint::{Governed, PolicyStage, PolicySubjectTrait};
pub use codes::PolicyCodes;
pub use compiler::{
    CacheKey, CompiledCache, MockPolicyCompilerTrait, PolicyCompiler, PolicyCompilerTrait,
};
pub use credentials::{CachedCredentialSource, CachedPeerCredentials, CredentialSource};
pub use governance::{
    CatalogGovernanceGate, CompiledGovernance, GovernanceGateTrait, MockGovernanceGateTrait,
};
pub use setup::FrozenExtensions;
pub use store::{MockPolicyStoreTrait, PolicyStoreTrait};
pub use target::PolicyTarget;
pub use vocabulary::CoreVocabulary;
