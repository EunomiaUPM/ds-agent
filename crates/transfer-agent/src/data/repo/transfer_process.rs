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

use crate::entities::commands::{EditTransferProcessCommand, NewTransferProcessCommand};
use crate::entities::filters::TransferProcessFilter;
use crate::entities::transfer_process::TransferProcess;
use thiserror::Error;
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Page, Sort};
use ymir_oauth::{Owner, OwnerScope};

#[mockall::automock]
#[async_trait::async_trait]
pub trait TransferProcessRepoTrait: Send + Sync {
    async fn get_all_transfer_processes(
        &self,
        scope: &OwnerScope,
        filters: &TransferProcessFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<TransferProcess>>;
    async fn count_transfer_processes(
        &self,
        scope: &OwnerScope,
        filters: &TransferProcessFilter,
    ) -> Outcome<u64>;
    async fn get_batch_transfer_processes(
        &self,
        scope: &OwnerScope,
        ids: &[Urn],
    ) -> Outcome<Vec<TransferProcess>>;
    async fn get_transfer_process_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<TransferProcess>>;
    /// The process one of whose identifiers (a pid, ours or the peer's) is `value`.
    async fn get_transfer_process_by_key_value(
        &self,
        scope: &OwnerScope,
        value: &str,
    ) -> Outcome<Option<TransferProcess>>;
    async fn create_transfer_process(
        &self,
        new_model: &NewTransferProcessCommand,
    ) -> Outcome<TransferProcess>;
    async fn put_transfer_process(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        edit_model: &EditTransferProcessCommand,
    ) -> Outcome<TransferProcess>;
    /// Returns the owner of the removed record.
    async fn delete_transfer_process(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner>;
}

#[derive(Debug, Error)]
pub enum TransferProcessRepoErrors {
    #[error("Transfer Process not found")]
    TransferProcessNotFound,
    #[error("Transfer Process version conflict")]
    VersionConflict,
    #[error("Invalid pagination cursor")]
    InvalidCursor,
    #[error("Error fetching transfer process. {0}")]
    ErrorFetchingTransferProcess(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error creating transfer process. {0}")]
    ErrorCreatingTransferProcess(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error deleting transfer process. {0}")]
    ErrorDeletingTransferProcess(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error updating transfer process. {0}")]
    ErrorUpdatingTransferProcess(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for TransferProcessRepoErrors {
    fn into_errors(self) -> ymir_core::errors::Errors {
        use crate::errors::TransferErrors;
        use ymir_core::errors::{BadFormat, Errors};
        match self {
            Self::TransferProcessNotFound => {
                Errors::missing_resource("transfer_process", self.to_string())
            }
            Self::VersionConflict => Errors::transfer_changed(),
            Self::InvalidCursor => Errors::format(BadFormat::Received, self.to_string()),
            other => Errors::db(other.to_string()).with_source(other),
        }
    }
}
