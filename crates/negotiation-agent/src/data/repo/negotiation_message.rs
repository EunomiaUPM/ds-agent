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

//! Message repository.

use crate::data::sea_orm::orm::negotiation_message;
use crate::data::sea_orm::orm::negotiation_message::NewNegotiationMessageModel;
use crate::entities::filters::NegotiationMessageFilter;
use thiserror::Error;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::errors::RepoIntoErrors;
use ymir_data::paginated_spec::{Page, Sort};
use ymir_oauth::{Owner, OwnerScope};

/// Persistence of negotiation messages, within the owner scope each call gives.
#[mockall::automock]
#[async_trait::async_trait]
pub trait NegotiationMessageRepoTrait: Send + Sync {
    /// Page of messages matching the filters.
    async fn get_all_negotiation_messages(
        &self,
        scope: &OwnerScope,
        filters: &NegotiationMessageFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<(Vec<negotiation_message::Model>, Option<u64>)>;

    async fn get_batch_negotiation_messages(
        &self,
        scope: &OwnerScope,
        ids: &[Urn],
    ) -> Outcome<Vec<negotiation_message::Model>>;

    /// Every message of the process.
    async fn get_messages_by_process_id(
        &self,
        scope: &OwnerScope,
        process_id: &Urn,
    ) -> Outcome<Vec<negotiation_message::Model>>;

    async fn get_negotiation_message_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<negotiation_message::Model>>;

    async fn create_negotiation_message(
        &self,
        new_model: &NewNegotiationMessageModel,
    ) -> Outcome<negotiation_message::Model>;

    /// Returns the owner of the removed record.
    async fn delete_negotiation_message(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner>;
}

/// Failures of the message repository, mapped onto `Errors`.
#[derive(Debug, Error)]
pub enum NegotiationMessageRepoErrors {
    #[error("Negotiation Message not found")]
    NegotiationMessageNotFound,
    #[error("Error fetching negotiation message. {0}")]
    ErrorFetchingNegotiationMessage(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error creating negotiation message. {0}")]
    ErrorCreatingNegotiationMessage(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error deleting negotiation message. {0}")]
    ErrorDeletingNegotiationMessage(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for NegotiationMessageRepoErrors {
    fn into_errors(self) -> ymir_core::errors::Errors {
        use ymir_core::errors::Errors;
        match self {
            Self::NegotiationMessageNotFound => {
                Errors::missing_resource("negotiation_message", self.to_string(), None)
            }
            other => Errors::db(other.to_string(), Some(Box::new(other))),
        }
    }
}
