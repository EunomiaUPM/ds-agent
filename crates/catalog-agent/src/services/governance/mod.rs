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

//! Governance policies: which capabilities (discover, negotiate) a resource grants to whom.
//! They never leave in DSP; a peer that may not discover a resource sees nothing, as if it did
//! not exist. The catalog is the one place they are decided.

pub mod service;

use std::collections::HashSet;

use common_access::facades::catalog::CatalogGovernance;
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

use crate::entities::governance::GovernancePolicy;
use crate::entities::resource::CatalogResource;

#[mockall::automock]
#[async_trait::async_trait]
pub trait GovernanceServiceTrait: Send + Sync {
    async fn get(&self, user: &UserInfo, resource: &Urn) -> Outcome<GovernancePolicy>;
    /// Compiles the grants as governance of the resource and stores them; a policy that does not
    /// compile (a prohibition, a contract action) is refused with its `POLICY_*` violations.
    async fn put(
        &self,
        user: &UserInfo,
        resource: &Urn,
        content: &Value,
    ) -> Outcome<GovernancePolicy>;
    async fn delete(&self, user: &UserInfo, resource: &Urn) -> Outcome<()>;
    /// The policies over `resource` and every resource it hangs from, up to the main catalog.
    async fn chain(&self, resource: &CatalogResource) -> Outcome<Vec<GovernancePolicy>>;
    /// What the chain of `resource`, as `user` reaches it, grants `peer`, with the reasons.
    async fn grants(
        &self,
        user: &UserInfo,
        resource: &Urn,
        peer: &str,
    ) -> Outcome<CatalogGovernance>;
    /// What the chain of `resource` grants `peer`: every policy of it has to grant a capability.
    async fn grants_of(&self, resource: &CatalogResource, peer: &str)
        -> Outcome<CatalogGovernance>;
    /// What `peer` is granted over `resource` for a checkpoint; a resource the catalog does not
    /// hold is governed by the main catalog alone.
    async fn peer_grants(&self, resource: &Urn, peer: &str) -> Outcome<CatalogGovernance>;
    /// The resources whose own policy does not let `peer` discover them.
    async fn hidden(&self, peer: &str) -> Outcome<HashSet<String>>;
}
