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

//! Persisted policy group store port (PRP + mutable `runtime_state`).

use ymir_core::errors::Outcome;

use crate::entities::{
    CompiledPolicyGroup, NewCompiledPolicyGroup, PolicyGroupStatus, UseReservationOutcome,
};

/// Stores compiled policy groups and atomically mutates their stateful runtime counters.
#[mockall::automock]
#[async_trait::async_trait]
pub trait PolicyGroupStoreTrait: Send + Sync {
    /// Creates or replaces a compiled policy group and its ordered plans.
    async fn put_group(&self, group: &NewCompiledPolicyGroup) -> Outcome<CompiledPolicyGroup>;

    /// Loads a compiled policy group by its `group_id`.
    async fn get_group(&self, group_id: &str) -> Outcome<Option<CompiledPolicyGroup>>;

    /// Updates the group's lifecycle status (such as `EXPIRED`, `REVOKED`, or `FULFILLED`).
    async fn set_group_status(&self, group_id: &str, status: PolicyGroupStatus) -> Outcome<()>;

    /// Removes a compiled policy group and its plans.
    async fn delete_group(&self, group_id: &str) -> Outcome<()>;

    /// Atomically reserves one use in `runtime_state`, marking `FULFILLED` if `limit` is reached.
    async fn reserve_use(
        &self,
        group_id: &str,
        limit: Option<u64>,
    ) -> Outcome<UseReservationOutcome>;

    /// Compensates a reserved use when upstream delivery failed before serving data.
    async fn refund_use(&self, group_id: &str) -> Outcome<()>;
}
