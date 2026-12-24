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

//! Connector instance use cases: resolve templates against parameters and persist.

pub mod service;

use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

use crate::entities::connector_instantiation::ConnectorInstantiationDto;
use connector_api::ConnectorInstanceDto;

/// Service interface for connector instance operations.
#[mockall::automock]
#[async_trait::async_trait]
pub trait ConnectorInstanceServiceTrait: Send + Sync {
    /// Instance `id` visible to the caller, or `None`.
    async fn get_instance_by_id(
        &self,
        user: &UserInfo,
        id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>>;
    /// Instance linked to the distribution, or `None`.
    async fn get_instance_by_distribution(
        &self,
        user: &UserInfo,
        distribution_id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>>;
    /// Validate parameters, resolve placeholders, and persist the instance.
    ///
    /// Idempotent: if an instance already exists for `distribution_id` it is
    /// updated in-place.
    async fn upsert_instance(
        &self,
        user: &UserInfo,
        instance_dto: &mut ConnectorInstantiationDto,
    ) -> Outcome<ConnectorInstanceDto>;
    /// Deletes the instance and its distribution links; a conflict while transfers use it.
    async fn delete_instance_by_id(&self, user: &UserInfo, id: &Urn) -> Outcome<()>;
    /// Keeps that `transfer` uses the instance, which the caller acts on.
    async fn start_use(&self, user: &UserInfo, id: &Urn, transfer: &Urn) -> Outcome<()>;
    /// Forgets that use; nothing to do when there was none or the caller does not act on `id`.
    async fn end_use(&self, user: &UserInfo, id: &Urn, transfer: &Urn) -> Outcome<()>;
}
