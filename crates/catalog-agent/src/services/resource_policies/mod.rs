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

//! The policies over a resource, its own and those it inherits, and who inherits from it.

pub mod service;
pub mod views;

use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_data::paginated_spec::{Page, Paginated};

use crate::services::resource_policies::views::{DependentView, ResourcePoliciesView};

#[mockall::automock]
#[async_trait::async_trait]
pub trait ResourcePoliciesServiceTrait: Send + Sync {
    /// Both families over a catalog or dataset `user` sees, each policy with where it comes from.
    async fn of_resource(&self, user: &UserInfo, resource: &Urn) -> Outcome<ResourcePoliciesView>;
    /// The datasets below a catalog, which every policy on it affects: those `user` sees, and how
    /// many there are in all. A dataset's policies affect nothing else.
    async fn dependents(
        &self,
        user: &UserInfo,
        resource: &Urn,
        page: &Page,
    ) -> Outcome<Paginated<DependentView>>;
}
