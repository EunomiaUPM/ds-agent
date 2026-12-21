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

//! Process repository.

use crate::data::sea_orm::orm::negotiation_process;
use crate::data::sea_orm::orm::negotiation_process::{
    EditNegotiationProcessModel, NewNegotiationProcessModel,
};
use crate::entities::filters::NegotiationProcessFilter;
use thiserror::Error;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::errors::RepoIntoErrors;
use ymir_data::paginated_spec::{Page, Sort};
use ymir_oauth::{Owner, OwnerScope};

/// Persistence of negotiation processes, within the owner scope each call gives.
#[mockall::automock]
#[async_trait::async_trait]
pub trait NegotiationProcessRepoTrait: Send + Sync {
    /// Page of processes matching the filters.
    async fn get_all_negotiation_processes(
        &self,
        scope: &OwnerScope,
        filters: &NegotiationProcessFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<(Vec<negotiation_process::Model>, Option<u64>)>;
    async fn get_batch_negotiation_processes(
        &self,
        scope: &OwnerScope,
        ids: &[Urn],
    ) -> Outcome<Vec<negotiation_process::Model>>;
    async fn get_negotiation_process_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<negotiation_process::Model>>;
    /// Process whose identifier under `key_id` equals `id`.
    async fn get_negotiation_process_by_key_id(
        &self,
        scope: &OwnerScope,
        key_id: &str,
        id: &Urn,
    ) -> Outcome<Option<negotiation_process::Model>>;
    /// Process whose own id or any identifier (a pid, ours or the peer's) equals `value`.
    async fn get_negotiation_process_by_key_value(
        &self,
        scope: &OwnerScope,
        value: &str,
    ) -> Outcome<Option<negotiation_process::Model>>;
    /// Process with `peer_id` whose own id or any identifier equals `value`.
    async fn get_negotiation_process_by_peer_and_key_value(
        &self,
        scope: &OwnerScope,
        peer_id: &str,
        value: &str,
    ) -> Outcome<Option<negotiation_process::Model>>;
    async fn create_negotiation_process(
        &self,
        new_model: &NewNegotiationProcessModel,
    ) -> Outcome<negotiation_process::Model>;
    async fn put_negotiation_process(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        edit_model: &EditNegotiationProcessModel,
    ) -> Outcome<negotiation_process::Model>;
    /// Returns the owner of the removed record.
    async fn delete_negotiation_process(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner>;
}

/// Failures of the process repository, mapped onto `Errors`.
#[derive(Debug, Error)]
pub enum NegotiationProcessRepoErrors {
    #[error("Negotiation Process not found")]
    NegotiationProcessNotFound,
    #[error("Negotiation Process version conflict")]
    VersionConflict,
    #[error("Invalid pagination cursor")]
    InvalidCursor,
    #[error("Error fetching negotiation process. {0}")]
    ErrorFetchingNegotiationProcess(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error creating negotiation process. {0}")]
    ErrorCreatingNegotiationProcess(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error deleting negotiation process. {0}")]
    ErrorDeletingNegotiationProcess(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error updating negotiation process. {0}")]
    ErrorUpdatingNegotiationProcess(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for NegotiationProcessRepoErrors {
    fn into_errors(self) -> ymir_core::errors::Errors {
        use crate::errors::NegotiationErrors;
        use ymir_core::errors::{BadFormat, Errors};
        match self {
            Self::NegotiationProcessNotFound => {
                Errors::missing_resource("negotiation_process", self.to_string())
            }
            Self::VersionConflict => Errors::negotiation_changed(),
            Self::InvalidCursor => Errors::format(BadFormat::Received, self.to_string()),
            other => Errors::db(other.to_string()).with_source(other),
        }
    }
}
