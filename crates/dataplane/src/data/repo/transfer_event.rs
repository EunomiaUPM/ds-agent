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

//! Diagnostic events.

use crate::data::sea_orm::orm::transfer_event;
use crate::data::sea_orm::orm::transfer_event::NewTransferEvent;
use crate::entities::filters::TransferEventFilter;
use thiserror::Error;
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Page, Sort};
use ymir_oauth::OwnerScope;

/// Persistence of diagnostic events emitted while a transfer runs.
#[mockall::automock]
#[async_trait::async_trait]
pub trait TransferEventRepo: Send + Sync + 'static {
    /// Page of events matching the filters.
    async fn get_all_transfer_events(
        &self,
        scope: &OwnerScope,
        filters: &TransferEventFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<transfer_event::Model>>;

    async fn count_transfer_events(
        &self,
        scope: &OwnerScope,
        filters: &TransferEventFilter,
    ) -> Outcome<u64>;

    /// Events found among `ids`, within `scope`.
    async fn get_batch_transfer_events(
        &self,
        scope: &OwnerScope,
        ids: &[Urn],
    ) -> Outcome<Vec<transfer_event::Model>>;

    /// Every event of the process.
    async fn get_all_transfer_events_by_process_id(
        &self,
        scope: &OwnerScope,
        process_id: &Urn,
    ) -> Outcome<Vec<transfer_event::Model>>;

    async fn get_transfer_event_by_id(
        &self,
        scope: &OwnerScope,
        transfer_event: &Urn,
    ) -> Outcome<Option<transfer_event::Model>>;

    async fn create_transfer_event(
        &self,
        new_transfer_event: &NewTransferEvent,
    ) -> Outcome<transfer_event::Model>;

    /// Persists a batch of diagnostic events; default falls back to sequential creates.
    async fn create_transfer_events_batch(
        &self,
        new_transfer_events: &[NewTransferEvent],
    ) -> Outcome<()> {
        for event in new_transfer_events {
            self.create_transfer_event(event).await?;
        }
        Ok(())
    }
}

/// Failures of the event repository, mapped onto `Errors`.
#[derive(Debug, Error)]
pub enum TransferEventRepoErrors {
    #[error("Transfer event not found")]
    TransferEventNotFound,
    #[error("Invalid pagination cursor")]
    InvalidCursor,
    #[error("Error fetching transfer event. {0}")]
    ErrorFetchingTransferEvent(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error creating transfer event. {0}")]
    ErrorCreatingTransferEvent(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error deleting transfer event. {0}")]
    ErrorDeletingTransferEvent(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error updating transfer event. {0}")]
    ErrorUpdatingTransferEvent(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for TransferEventRepoErrors {}
