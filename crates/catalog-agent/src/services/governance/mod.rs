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

//! Governance policies: who may see a resource and what hangs from it. They never leave in DSP;
//! a peer they deny sees nothing, as if the resource did not exist.

pub mod service;
pub mod store;

use std::collections::HashSet;

use serde_json::Value;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::oauth::UserInfo;

use crate::entities::governance::GovernancePolicy;
use crate::entities::resource::CatalogResource;

#[mockall::automock]
#[async_trait::async_trait]
pub trait GovernanceServiceTrait: Send + Sync {
    async fn get(&self, user: &UserInfo, resource: &Urn) -> Outcome<GovernancePolicy>;
    /// Compiles the rules as a `Set` over the resource and stores them; a policy that does not
    /// compile is refused with its `POLICY_*` violations.
    async fn put(
        &self,
        user: &UserInfo,
        resource: &Urn,
        content: &Value,
    ) -> Outcome<GovernancePolicy>;
    async fn delete(&self, user: &UserInfo, resource: &Urn) -> Outcome<()>;
    /// The policies over `resource` and every resource it hangs from, up to the main catalog.
    async fn chain(&self, resource: &CatalogResource) -> Outcome<Vec<GovernancePolicy>>;
    /// Whether `peer` may discover `resource`: every policy of its chain has to let it.
    async fn visible(&self, user: &UserInfo, resource: &Urn, peer: &str) -> Outcome<bool>;
    /// The resources whose own policy does not let `peer` discover them.
    async fn hidden(&self, peer: &str) -> Outcome<HashSet<String>>;
}
