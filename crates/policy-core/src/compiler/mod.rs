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

//! Compiler port (PAP): turns ODRL policies into engine-ready serializable [`CompiledPolicy`] plans.

mod cache;
mod coherence;
mod service;

pub use cache::{CacheKey, CompiledCache};
pub use service::PolicyCompiler;

use common_validation::Violations;
use policy_spi::compiled::CompiledPolicy;
use policy_spi::odrl::OdrlPolicy;

use crate::CompiledGovernance;

/// Compiles contract and governance policies into persisted or evaluated plans.
#[mockall::automock]
pub trait PolicyCompilerTrait: Send + Sync {
    /// Active vocabulary version recorded alongside compiled plans.
    fn vocabulary_version(&self) -> String;

    /// Compiles an offer or agreement into a serializable [`CompiledPolicy`].
    fn compile_contract(&self, policy: &OdrlPolicy) -> Result<CompiledPolicy, Violations>;

    /// Compiles a governance `Set` for `resource`.
    fn compile_governance(
        &self,
        resource: &str,
        policy: &OdrlPolicy,
    ) -> Result<CompiledGovernance, Violations>;
}

impl PolicyCompilerTrait for PolicyCompiler {
    fn vocabulary_version(&self) -> String {
        self.vocabulary_version()
    }

    fn compile_contract(&self, policy: &OdrlPolicy) -> Result<CompiledPolicy, Violations> {
        self.compile(policy)
    }

    fn compile_governance(
        &self,
        resource: &str,
        policy: &OdrlPolicy,
    ) -> Result<CompiledGovernance, Violations> {
        self.governance(resource, policy)
    }
}
