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

use crate::entities::commands::NewTransferMessageCommand;
use crate::entities::filters::TransferMessageFilter;
use crate::entities::transfer_message::TransferMessage;
use thiserror::Error;
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::query::{Page, Sort};
use ymir_oauth::{Owner, OwnerScope};

#[mockall::automock]
#[async_trait::async_trait]
pub trait TransferMessageRepoTrait: Send + Sync {
    async fn get_all_transfer_messages(
        &self,
        scope: &OwnerScope,
        filters: &TransferMessageFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<TransferMessage>>;
    async fn count_transfer_messages(
        &self,
        scope: &OwnerScope,
        filters: &TransferMessageFilter,
    ) -> Outcome<u64>;

    async fn get_messages_by_process_id(
        &self,
        scope: &OwnerScope,
        process_id: &Urn,
        filters: &TransferMessageFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<TransferMessage>>;

    async fn get_transfer_message_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<TransferMessage>>;

    async fn create_transfer_message(
        &self,
        cmd: &NewTransferMessageCommand,
    ) -> Outcome<TransferMessage>;

    /// Returns the owner of the removed record.
    async fn delete_transfer_message(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner>;
}

#[derive(Debug, Error)]
pub enum TransferMessageRepoErrors {
    #[error("Transfer Message not found")]
    TransferMessageNotFound,
    #[error("Invalid pagination cursor")]
    InvalidCursor,
    #[error("Error fetching transfer message. {0}")]
    ErrorFetchingTransferMessage(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error creating transfer message. {0}")]
    ErrorCreatingTransferMessage(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error deleting transfer message. {0}")]
    ErrorDeletingTransferMessage(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for TransferMessageRepoErrors {
    fn into_errors(self) -> ymir_core::errors::Errors {
        use ymir_core::errors::{BadFormat, Errors};
        match self {
            Self::TransferMessageNotFound => {
                Errors::missing_resource("transfer_message", self.to_string(), None)
            }
            Self::InvalidCursor => Errors::format(BadFormat::Received, self.to_string(), None),
            other => Errors::db(other.to_string(), Some(Box::new(other))),
        }
    }
}
