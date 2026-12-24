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

//! The governance gate: what the governance of a resource grants a peer. The catalog decides it,
//! where the policies live; other agents ask through the catalog facade.

mod compiled;
mod facade;

use catalog_api::CatalogGovernance;
use ymir_core::errors::Outcome;

pub use compiled::CompiledGovernance;
pub use facade::CatalogGovernanceGate;

#[mockall::automock]
#[async_trait::async_trait]
pub trait GovernanceGateTrait: Send + Sync {
    /// The capabilities granted to `peer` over `resource` and what it hangs from.
    async fn grants(&self, resource: &str, peer: &str) -> Outcome<CatalogGovernance>;
}
