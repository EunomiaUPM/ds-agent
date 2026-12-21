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

//! Agreement repository.

use chrono::{DateTime, Utc};
use thiserror::Error;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::errors::RepoIntoErrors;
use ymir_data::paginated_spec::{Page, Sort};
use ymir_oauth::{Owner, OwnerScope};

use crate::data::sea_orm::orm::agreement;
use crate::data::sea_orm::orm::agreement::{AgreementTransition, NewAgreementModel};
use crate::entities::filters::AgreementFilter;
use crate::errors::AgreementErrors;

/// Persistence of agreements, within the owner scope each call gives.
#[mockall::automock]
#[async_trait::async_trait]
pub trait AgreementRepoTrait: Send + Sync {
    /// Page of agreements matching the filters.
    async fn get_all_agreements(
        &self,
        scope: &OwnerScope,
        filters: &AgreementFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<(Vec<agreement::Model>, Option<u64>)>;
    async fn get_batch_agreements(
        &self,
        scope: &OwnerScope,
        ids: &[Urn],
    ) -> Outcome<Vec<agreement::Model>>;
    async fn get_agreement_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<agreement::Model>>;
    /// Agreement reached in the process.
    async fn get_agreement_by_negotiation_process(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<agreement::Model>>;
    /// Agreements where `id` is the consumer.
    async fn get_agreements_by_assignee(
        &self,
        scope: &OwnerScope,
        id: &str,
    ) -> Outcome<Vec<agreement::Model>>;

    /// Agreements where `id` is the provider.
    async fn get_agreements_by_assigner(
        &self,
        scope: &OwnerScope,
        id: &str,
    ) -> Outcome<Vec<agreement::Model>>;

    /// Agreement carried by the message.
    async fn get_agreement_by_negotiation_message(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<agreement::Model>>;
    async fn create_agreement(&self, new_model: &NewAgreementModel) -> Outcome<agreement::Model>;
    /// Applies the transition if the current state allows it; a conflict otherwise.
    async fn transition(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        transition: &AgreementTransition,
    ) -> Outcome<agreement::Model>;
    /// Sets whether `/open` serves the agreement, bumping its version.
    async fn set_published(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        published: bool,
    ) -> Outcome<agreement::Model>;
    /// Ends as EXPIRED up to `limit` ACTIVE agreements due at `now`, skipping rows another
    /// replica holds; within a transaction.
    async fn expire_due(&self, now: DateTime<Utc>, limit: u64) -> Outcome<Vec<agreement::Model>>;
    /// Returns the owner of the removed record.
    async fn delete_agreement(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner>;
}

/// Failures of the agreement repository, mapped onto `Errors`.
#[derive(Debug, Error)]
pub enum AgreementRepoErrors {
    #[error("Agreement not found")]
    AgreementNotFound,
    #[error("Agreement cannot move from {from} to {to}")]
    InvalidTransition { from: String, to: String },
    #[error("Error fetching agreement. {0}")]
    ErrorFetchingAgreement(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error creating agreement. {0}")]
    ErrorCreatingAgreement(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error updating agreement. {0}")]
    ErrorUpdatingAgreement(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error deleting agreement. {0}")]
    ErrorDeletingAgreement(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for AgreementRepoErrors {
    fn into_errors(self) -> ymir_core::errors::Errors {
        use ymir_core::errors::Errors;
        match self {
            Self::AgreementNotFound => Errors::missing_resource("agreement", self.to_string()),
            Self::InvalidTransition { from, to } => Errors::invalid_transition(from, to),
            other => Errors::db(other.to_string()).with_source(other),
        }
    }
}
