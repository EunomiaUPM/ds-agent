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

use chrono::{DateTime, Utc};
use common_access::facades::agreement::AgreementState;
use sea_orm::sea_query::{LockBehavior, LockType};
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, Select,
};
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Page, SelectCursorExt, Sort};
use ymir_data::query::FilterApplier;
use ymir_data::repo::sea_orm::Executor;
use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

use crate::data::repo::agreement::{AgreementRepoErrors, AgreementRepoTrait};
use crate::data::sea_orm::orm::agreement;
use crate::data::sea_orm::orm::agreement::{AgreementTransition, Model, NewAgreementModel};
use crate::entities::filters::AgreementFilter;

impl FilterApplier<Select<agreement::Entity>> for AgreementFilter {
    fn apply_to(&self, mut q: Select<agreement::Entity>) -> Select<agreement::Entity> {
        if let Some(ref id) = self.id {
            q = q.filter(agreement::Column::Id.eq(id));
        }
        if let Some(ref user_id) = self.user_id {
            q = q.filter(agreement::Column::UserId.eq(user_id));
        }
        if let Some(ref process_id) = self.process_id {
            q = q.filter(agreement::Column::NegotiationAgentProcessId.eq(process_id));
        }
        if let Some(ref consumer_id) = self.consumer_id {
            q = q.filter(agreement::Column::ConsumerParticipantId.eq(consumer_id));
        }
        if let Some(ref provider_id) = self.provider_id {
            q = q.filter(agreement::Column::ProviderParticipantId.eq(provider_id));
        }
        if let Some(ref target) = self.target {
            q = q.filter(agreement::Column::Target.eq(target));
        }
        if let Some(ref state) = self.state {
            q = q.filter(agreement::Column::State.eq(state.to_uppercase()));
        }
        if let Some(after) = self.created_after {
            q = q.filter(agreement::Column::CreatedAt.gte(after));
        }
        if let Some(before) = self.created_before {
            q = q.filter(agreement::Column::CreatedAt.lte(before));
        }
        q
    }
}

pub struct AgreementRepoForSql {
    db_connection: Executor,
}

impl AgreementRepoForSql {
    pub fn new(db_connection: Executor) -> Self {
        Self { db_connection }
    }

    /// Writes the transition on a row already checked, bumping its version.
    async fn apply(db: &Executor, row: Model, transition: &AgreementTransition) -> Outcome<Model> {
        let version = row.version;
        let mut active: agreement::ActiveModel = row.into();
        active.state = ActiveValue::Set(transition.target());
        match transition {
            AgreementTransition::Activate {
                signed_at,
                valid_until,
                vocabulary_version,
            } => {
                active.signed_at = ActiveValue::Set(Some((*signed_at).into()));
                active.valid_until = ActiveValue::Set(Some((*valid_until).into()));
                active.vocabulary_version = ActiveValue::Set(vocabulary_version.clone());
            }
            AgreementTransition::End { reason, at, .. } => {
                active.ended_at = ActiveValue::Set(Some((*at).into()));
                active.end_reason = ActiveValue::Set(Some(reason.clone()));
            }
        }
        active.version = ActiveValue::Set(version + 1);
        active.updated_at = ActiveValue::Set(Some(Utc::now().into()));
        active
            .update(db)
            .await
            .map_err(|e| AgreementRepoErrors::ErrorUpdatingAgreement(e.into()).into_errors())
    }
}

#[async_trait::async_trait]
impl AgreementRepoTrait for AgreementRepoForSql {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_all_agreements(
        &self,
        scope: &OwnerScope,
        filters: &AgreementFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<(Vec<Model>, Option<u64>)> {
        let mut q = agreement::Entity::find().filter(scope.condition(
            agreement::Column::UserId,
            agreement::Column::UserRole,
            agreement::Column::Visibility,
        ));
        q = filters.apply_to(q);

        let total = q
            .clone()
            .count(&self.db_connection)
            .await
            .map_err(|e| AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors())?;

        let items = q
            .apply_cursor_pagination_with_tie_break(
                page,
                sort,
                agreement::Column::CreatedAt,
                agreement::Column::Id,
            )
            .all(&self.db_connection)
            .await
            .map_err(|e| AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors())?;

        Ok((items, Some(total)))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_batch_agreements(&self, scope: &OwnerScope, ids: &[Urn]) -> Outcome<Vec<Model>> {
        let agreement_ids = ids.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let agreements = agreement::Entity::find()
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .filter(agreement::Column::Id.is_in(agreement_ids))
            .all(&self.db_connection)
            .await;

        match agreements {
            Ok(agreements) => Ok(agreements),
            Err(e) => Err(AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_agreement_by_id(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Option<Model>> {
        let aid = id.to_string();
        let agreement = agreement::Entity::find_by_id(aid)
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await;

        match agreement {
            Ok(agreement) => Ok(agreement),
            Err(e) => Err(AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_agreement_by_negotiation_process(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<Model>> {
        let pid = id.to_string();
        let agreement = agreement::Entity::find()
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .filter(agreement::Column::NegotiationAgentProcessId.eq(pid))
            .one(&self.db_connection)
            .await;

        match agreement {
            Ok(agreement) => Ok(agreement),
            Err(e) => Err(AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_agreements_by_assignee(
        &self,
        scope: &OwnerScope,
        id: &str,
    ) -> Outcome<Vec<Model>> {
        let agreement = agreement::Entity::find()
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .filter(agreement::Column::ConsumerParticipantId.eq(id))
            .all(&self.db_connection)
            .await;

        match agreement {
            Ok(agreement) => Ok(agreement),
            Err(e) => Err(AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_agreements_by_assigner(
        &self,
        scope: &OwnerScope,
        id: &str,
    ) -> Outcome<Vec<Model>> {
        let agreement = agreement::Entity::find()
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .filter(agreement::Column::ProviderParticipantId.eq(id))
            .all(&self.db_connection)
            .await;

        match agreement {
            Ok(agreement) => Ok(agreement),
            Err(e) => Err(AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_agreement_by_negotiation_message(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<Model>> {
        let mid = id.to_string();
        let agreement = agreement::Entity::find()
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .filter(agreement::Column::NegotiationAgentMessageId.eq(mid))
            .one(&self.db_connection)
            .await;

        match agreement {
            Ok(agreement) => Ok(agreement),
            Err(e) => Err(AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn create_agreement(&self, new_model: &NewAgreementModel) -> Outcome<Model> {
        let model: agreement::ActiveModel = new_model.clone().into();
        let result = agreement::Entity::insert(model)
            .exec_with_returning(&self.db_connection)
            .await;

        match result {
            Ok(agreement) => Ok(agreement),
            Err(e) => Err(AgreementRepoErrors::ErrorCreatingAgreement(e.into()).into_errors()),
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn transition(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        transition: &AgreementTransition,
    ) -> Outcome<Model> {
        let current = agreement::Entity::find_by_id(id.to_string())
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await
            .map_err(|e| AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors())?
            .ok_or_else(|| AgreementRepoErrors::AgreementNotFound.into_errors())?;
        let target = transition.target();
        if !current.state.can_become(target) {
            return Err(AgreementRepoErrors::InvalidTransition {
                from: current.state.to_string(),
                to: target.to_string(),
            }
            .into_errors());
        }
        Self::apply(&self.db_connection, current, transition).await
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn set_published(&self, scope: &OwnerScope, id: &Urn, published: bool) -> Outcome<Model> {
        let current = agreement::Entity::find_by_id(id.to_string())
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .one(&self.db_connection)
            .await
            .map_err(|e| AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors())?
            .ok_or_else(|| AgreementRepoErrors::AgreementNotFound.into_errors())?;
        let version = current.version;
        let mut active: agreement::ActiveModel = current.into();
        active.published = ActiveValue::Set(published);
        active.version = ActiveValue::Set(version + 1);
        active.updated_at = ActiveValue::Set(Some(Utc::now().into()));
        active
            .update(&self.db_connection)
            .await
            .map_err(|e| AgreementRepoErrors::ErrorUpdatingAgreement(e.into()).into_errors())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn expire_due(&self, now: DateTime<Utc>, limit: u64) -> Outcome<Vec<Model>> {
        let due = agreement::Entity::find()
            .filter(agreement::Column::State.eq(AgreementState::Active))
            .filter(agreement::Column::ValidUntil.lte(now))
            .order_by_asc(agreement::Column::ValidUntil)
            .limit(limit)
            .lock_with_behavior(LockType::Update, LockBehavior::SkipLocked)
            .all(&self.db_connection)
            .await
            .map_err(|e| AgreementRepoErrors::ErrorFetchingAgreement(e.into()).into_errors())?;
        let expire = AgreementTransition::End {
            state: AgreementState::Expired,
            reason: "valid_until reached".into(),
            at: now,
        };
        let mut expired = Vec::with_capacity(due.len());
        for row in due {
            expired.push(Self::apply(&self.db_connection, row, &expire).await?);
        }
        Ok(expired)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_agreement(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner> {
        let aid = id.to_string();
        let result = agreement::Entity::delete_many()
            .filter(agreement::Column::Id.eq(&aid))
            .filter(scope.condition(
                agreement::Column::UserId,
                agreement::Column::UserRole,
                agreement::Column::Visibility,
            ))
            .exec_with_returning(&self.db_connection)
            .await;

        match result {
            Ok(rows) => rows
                .into_iter()
                .next()
                .map(|row| row.owner())
                .ok_or_else(|| AgreementRepoErrors::AgreementNotFound.into_errors()),
            Err(e) => Err(AgreementRepoErrors::ErrorDeletingAgreement(e.into()).into_errors()),
        }
    }
}
