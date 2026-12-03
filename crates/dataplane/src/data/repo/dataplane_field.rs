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

//! Process fields.

use crate::data::sea_orm::orm::dataplane_field;
use ymir_oauth::{Owner, OwnerScope};
use crate::data::sea_orm::orm::dataplane_field::{EditDataPlaneFieldModel, NewDataPlaneFieldModel};
use thiserror::Error;
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};

/// Persistence of the key/value fields attached to a dataplane process.
#[mockall::automock]
#[async_trait::async_trait]
pub trait DataplaneFieldRepoTrait: Send + Sync + 'static {
    async fn get_all_dataplane_fields_by_process_id(
        &self,
        scope: &OwnerScope,
        process_id: &Urn,
    ) -> Outcome<Vec<dataplane_field::Model>>;

    async fn get_dataplane_field_by_id(
        &self,
        scope: &OwnerScope,
        field_id: &Urn,
    ) -> Outcome<Option<dataplane_field::Model>>;

    /// Stores a field of the process; it belongs to `owner`, the process's.
    async fn create_dataplane_field(
        &self,
        owner: &Owner,
        process_id: &Urn,
        new_dataplane_field: &NewDataPlaneFieldModel,
    ) -> Outcome<dataplane_field::Model>;

    async fn put_dataplane_field(
        &self,
        scope: &OwnerScope,
        field_id: &Urn,
        edit_field: &EditDataPlaneFieldModel,
    ) -> Outcome<dataplane_field::Model>;

    async fn delete_dataplane_field(&self, scope: &OwnerScope, field_id: &Urn) -> Outcome<()>;

    async fn delete_all_dataplane_fields_by_process_id(
        &self,
        scope: &OwnerScope,
        process_id: &Urn,
    ) -> Outcome<()>;
}

/// Failures of the field repository, mapped onto `Errors`.
#[derive(Debug, Error)]
pub enum DataplaneFieldRepoErrors {
    #[error("Dataplane field not found")]
    DataplaneFieldNotFound,
    #[error("Error fetching dataplane field. {0}")]
    ErrorFetchingDataplaneField(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error creating dataplane field. {0}")]
    ErrorCreatingDataplaneField(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error deleting dataplane field. {0}")]
    ErrorDeletingDataplaneField(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error updating dataplane field. {0}")]
    ErrorUpdatingDataplaneField(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for DataplaneFieldRepoErrors {}
