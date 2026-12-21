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

use sea_orm::{
    ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QuerySelect,
};
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::paginated_spec::{Cursor, Page, SelectCursorExt, Sort};
use ymir_data::repo::sea_orm::Executor;
use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

use crate::data::repo::transfer_message::{TransferMessageRepoErrors, TransferMessageRepoTrait};
use crate::data::sea_orm::orm;
use crate::data::sea_orm::orm::OrmCodec;
use crate::entities::commands::NewTransferMessageCommand;
use crate::entities::filters::TransferMessageFilter;
use crate::entities::transfer_message::TransferMessage;

pub struct SeaOrmTransferMessageRepo {
    db: Executor,
}

impl SeaOrmTransferMessageRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn fetch_err(e: sea_orm::DbErr) -> ymir_core::errors::Errors {
        TransferMessageRepoErrors::ErrorFetchingTransferMessage(Box::new(e)).into_errors()
    }

    fn apply_base_filters(
        mut q: sea_orm::Select<orm::transfer_message::Entity>,
        scope: &OwnerScope,
        filters: &TransferMessageFilter,
    ) -> sea_orm::Select<orm::transfer_message::Entity> {
        q = q.filter(scope.condition(
            orm::transfer_message::Column::UserId,
            orm::transfer_message::Column::UserRole,
            orm::transfer_message::Column::Visibility,
        ));
        if let Some(user_id) = &filters.user_id {
            q = q.filter(orm::transfer_message::Column::UserId.eq(user_id.as_str()));
        }
        if let Some(dir) = &filters.direction {
            q = q.filter(orm::transfer_message::Column::Direction.eq(OrmCodec::ser_enum(dir)));
        }
        if let Some(protocol) = &filters.protocol {
            q = q.filter(orm::transfer_message::Column::Protocol.eq(OrmCodec::ser_enum(protocol)));
        }
        if let Some(state) = &filters.state_transition_to {
            q = q.filter(orm::transfer_message::Column::StateTransitionTo.eq(state.0.as_str()));
        }
        if let Some(after) = filters.created_after {
            q = q.filter(orm::transfer_message::Column::OccurredAt.gt(after));
        }
        if let Some(before) = filters.created_before {
            q = q.filter(orm::transfer_message::Column::OccurredAt.lt(before));
        }
        q
    }

    /// Messages are ordered by when they occurred only: ascending when asked, descending
    /// otherwise; the cursor carries that time and the id.
    fn apply_page_and_sort(
        &self,
        q: sea_orm::Select<orm::transfer_message::Entity>,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<sea_orm::Select<orm::transfer_message::Entity>> {
        if let Some(cursor) = &page.cursor {
            Cursor::decode(cursor)
                .map_err(|_| TransferMessageRepoErrors::InvalidCursor.into_errors())?;
        }
        let sort = match sort {
            Sort::CreatedAtAsc => Sort::CreatedAtAsc,
            _ => Sort::CreatedAtDesc,
        };
        Ok(q.apply_cursor_pagination_with_tie_break(
            page,
            sort,
            orm::transfer_message::Column::OccurredAt,
            orm::transfer_message::Column::Id,
        ))
    }
}

#[async_trait::async_trait]
impl TransferMessageRepoTrait for SeaOrmTransferMessageRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_all_transfer_messages(
        &self,
        scope: &OwnerScope,
        filters: &TransferMessageFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<TransferMessage>> {
        let q = Self::apply_base_filters(orm::transfer_message::Entity::find(), scope, filters);
        let q = self.apply_page_and_sort(q, page, sort)?;
        q.limit(u64::from(page.limit))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .into_iter()
            .map(orm::transfer_message::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count_transfer_messages(
        &self,
        scope: &OwnerScope,
        filters: &TransferMessageFilter,
    ) -> Outcome<u64> {
        Self::apply_base_filters(orm::transfer_message::Entity::find(), scope, filters)
            .count(&self.db)
            .await
            .map_err(Self::fetch_err)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_messages_by_process_id(
        &self,
        scope: &OwnerScope,
        process_id: &Urn,
        filters: &TransferMessageFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<TransferMessage>> {
        let q = orm::transfer_message::Entity::find()
            .filter(orm::transfer_message::Column::TransferProcessId.eq(process_id.to_string()));
        let q = Self::apply_base_filters(q, scope, filters);
        let q = self.apply_page_and_sort(q, page, sort)?;
        q.limit(u64::from(page.limit))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .into_iter()
            .map(orm::transfer_message::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_transfer_message_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<TransferMessage>> {
        let q = orm::transfer_message::Entity::find_by_id(id.to_string()).filter(scope.condition(
            orm::transfer_message::Column::UserId,
            orm::transfer_message::Column::UserRole,
            orm::transfer_message::Column::Visibility,
        ));
        q.one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(orm::transfer_message::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn create_transfer_message(
        &self,
        cmd: &NewTransferMessageCommand,
    ) -> Outcome<TransferMessage> {
        orm::transfer_message::ActiveModel::from_domain(&TransferMessage::from_cmd(cmd)?)
            .insert(&self.db)
            .await
            .map_err(|e| {
                TransferMessageRepoErrors::ErrorCreatingTransferMessage(Box::new(e)).into_errors()
            })
            .and_then(orm::transfer_message::Model::into_domain)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_transfer_message(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner> {
        let q = orm::transfer_message::Entity::delete_many()
            .filter(orm::transfer_message::Column::Id.eq(id.to_string()))
            .filter(scope.condition(
                orm::transfer_message::Column::UserId,
                orm::transfer_message::Column::UserRole,
                orm::transfer_message::Column::Visibility,
            ));
        let rows = q.exec_with_returning(&self.db).await.map_err(|e| {
            TransferMessageRepoErrors::ErrorDeletingTransferMessage(Box::new(e)).into_errors()
        })?;
        rows.into_iter()
            .next()
            .map(|row| row.owner())
            .ok_or_else(|| TransferMessageRepoErrors::TransferMessageNotFound.into_errors())
    }
}
