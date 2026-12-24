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

//! What other agents ask the connector.

use crate::ConnectorInstanceDto;
use urn::Urn;
use ymir_core::errors::Outcome;

/// Connector instances as seen by agents outside the catalog (dataplane, transfer).
#[mockall::automock]
#[async_trait::async_trait]
pub trait ConnectorInstanceFacadeTrait: Send + Sync {
    /// Instance `id`, or `None`. In-process flows that already know which instance they want:
    /// no owner is checked.
    async fn get_instance_by_id(&self, id: &Urn) -> Outcome<Option<ConnectorInstanceDto>>;

    /// Instance linked to the distribution, or `None`; no owner is checked either.
    async fn get_instance_by_distribution(
        &self,
        distribution_id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>>;

    /// `transfer` uses `instance` from now on, so nobody deletes it; saying it twice is once. A
    /// missing-resource error when there is no such instance.
    async fn start_use(&self, instance: &Urn, transfer: &Urn) -> Outcome<()>;

    /// `transfer` no longer uses `instance`; nothing to do when it did not.
    async fn end_use(&self, instance: &Urn, transfer: &Urn) -> Outcome<()>;
}
