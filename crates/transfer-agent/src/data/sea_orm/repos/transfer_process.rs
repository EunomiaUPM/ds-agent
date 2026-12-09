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

use std::sync::Arc;
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

use crate::data::repo::transfer_process::{TransferProcessRepoErrors, TransferProcessRepoTrait};
use crate::data::sea_orm::orm::OrmCodec;
use crate::data::sea_orm::orm::transfer_process as orm;
use crate::entities::commands::{EditTransferProcessCommand, NewTransferProcessCommand};
use crate::entities::filters::TransferProcessFilter;
use crate::entities::transfer_process::TransferProcess;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DatabaseConnection, EntityTrait, PaginatorTrait, QueryFilter,
    QueryOrder, QuerySelect, TransactionTrait,
};
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_core::utils::parse_urn;
use ymir_data::paginated_spec::Cursor;
use ymir_data::query::{Page, Sort};

pub struct SeaOrmTransferProcessRepo {
    db: Arc<DatabaseConnection>,
}

impl SeaOrmTransferProcessRepo {
    pub fn new(db: Arc<DatabaseConnection>) -> Self {
        Self { db }
    }

    fn fetch_err(e: sea_orm::DbErr) -> ymir_core::errors::Errors {
        TransferProcessRepoErrors::ErrorFetchingTransferProcess(Box::new(e)).into_errors()
    }

    fn decode_cursor(&self, cursor: &str) -> Outcome<chrono::DateTime<chrono::FixedOffset>> {
        Cursor::decode_timestamp(cursor)
            .map_err(|_| TransferProcessRepoErrors::InvalidCursor.into_errors())
    }

    fn apply_base_filters(
        mut q: sea_orm::Select<orm::Entity>,
        scope: &OwnerScope,
        filters: &TransferProcessFilter,
    ) -> sea_orm::Select<orm::Entity> {
        q = q.filter(scope.condition(
            orm::Column::UserId,
            orm::Column::UserRole,
            orm::Column::Visibility,
        ));
        if let Some(user_id) = &filters.user_id {
            q = q.filter(orm::Column::UserId.eq(user_id.as_str()));
        }
        if let Some(protocol) = &filters.protocol {
            q = q.filter(orm::Column::Protocol.eq(OrmCodec::ser_enum(protocol)));
        }
        if let Some(state) = &filters.state {
            let state_str = state.0.as_str();
            let upper = state_str.to_uppercase();
            q = q.filter(
                orm::Column::ProtocolState
                    .eq(state_str)
                    .or(orm::Column::ProtocolState.eq(upper.as_str())),
            );
        }
        if let Some(role) = &filters.role {
            q = q.filter(orm::Column::Role.eq(OrmCodec::ser_enum(role)));
        }
        if let Some(agreement_id) = &filters.agreement_id {
            q = q.filter(orm::Column::AgreementId.eq(agreement_id.to_string()));
        }
        if let Some(peer) = &filters.peer_participant_id {
            q = q.filter(orm::Column::PeerParticipantId.eq(peer.to_string()));
        }
        if let Some(after) = filters.created_after {
            q = q.filter(orm::Column::CreatedAt.gt(after));
        }
        if let Some(before) = filters.created_before {
            q = q.filter(orm::Column::CreatedAt.lt(before));
        }
        q
    }
}

#[async_trait::async_trait]
impl TransferProcessRepoTrait for SeaOrmTransferProcessRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_all_transfer_processes(
        &self,
        scope: &OwnerScope,
        filters: &TransferProcessFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Vec<TransferProcess>> {
        let mut q = Self::apply_base_filters(orm::Entity::find(), scope, filters);

        if let Some(cursor) = &page.cursor {
            let cursor_dt = self.decode_cursor(cursor)?;
            q = match sort {
                Sort::CreatedAtAsc => q.filter(orm::Column::CreatedAt.gt(cursor_dt)),
                Sort::UpdatedAtAsc => q.filter(orm::Column::UpdatedAt.gt(cursor_dt)),
                Sort::UpdatedAtDesc => q.filter(orm::Column::UpdatedAt.lt(cursor_dt)),
                _ => q.filter(orm::Column::CreatedAt.lt(cursor_dt)),
            };
        } else if let Some(p) = page.page.filter(|p| *p > 1) {
            q = q.offset(u64::from(p - 1) * u64::from(page.limit));
        }

        q = match sort {
            Sort::CreatedAtAsc => q
                .order_by_asc(orm::Column::CreatedAt)
                .order_by_asc(orm::Column::Id),
            Sort::UpdatedAtAsc => q
                .order_by_asc(orm::Column::UpdatedAt)
                .order_by_asc(orm::Column::Id),
            Sort::UpdatedAtDesc => q
                .order_by_desc(orm::Column::UpdatedAt)
                .order_by_desc(orm::Column::Id),
            _ => q
                .order_by_desc(orm::Column::CreatedAt)
                .order_by_desc(orm::Column::Id),
        };

        q.limit(page.limit as u64)
            .all(self.db.as_ref())
            .await
            .map_err(Self::fetch_err)?
            .into_iter()
            .map(orm::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count_transfer_processes(
        &self,
        scope: &OwnerScope,
        filters: &TransferProcessFilter,
    ) -> Outcome<u64> {
        Self::apply_base_filters(orm::Entity::find(), scope, filters)
            .count(self.db.as_ref())
            .await
            .map_err(Self::fetch_err)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_batch_transfer_processes(
        &self,
        scope: &OwnerScope,
        ids: &[Urn],
    ) -> Outcome<Vec<TransferProcess>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let id_strings: Vec<String> = ids.iter().map(|u| u.to_string()).collect();
        let q = orm::Entity::find()
            .filter(orm::Column::Id.is_in(id_strings))
            .filter(scope.condition(
                orm::Column::UserId,
                orm::Column::UserRole,
                orm::Column::Visibility,
            ));
        q.all(self.db.as_ref())
            .await
            .map_err(Self::fetch_err)?
            .into_iter()
            .map(orm::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_transfer_process_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<TransferProcess>> {
        let q = orm::Entity::find_by_id(id.to_string()).filter(scope.condition(
            orm::Column::UserId,
            orm::Column::UserRole,
            orm::Column::Visibility,
        ));
        q.one(self.db.as_ref())
            .await
            .map_err(Self::fetch_err)?
            .map(orm::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_transfer_process_by_key_value(
        &self,
        scope: &OwnerScope,
        value: &str,
    ) -> Outcome<Option<TransferProcess>> {
        use crate::data::sea_orm::orm::transfer_identifier as ident_orm;

        // Pids are global: find the identifier whoever owns it, then the process in `scope`.
        let ident = ident_orm::Entity::find()
            .filter(ident_orm::Column::Value.eq(value))
            .one(self.db.as_ref())
            .await
            .map_err(Self::fetch_err)?;

        match ident {
            None => Ok(None),
            Some(i) => {
                self.get_transfer_process_by_id(scope, &parse_urn(&i.transfer_process_id)?)
                    .await
            }
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn create_transfer_process(
        &self,
        cmd: &NewTransferProcessCommand,
    ) -> Outcome<TransferProcess> {
        orm::ActiveModel::from_cmd(cmd)?
            .insert(self.db.as_ref())
            .await
            .map_err(|e| {
                TransferProcessRepoErrors::ErrorCreatingTransferProcess(Box::new(e)).into_errors()
            })
            .and_then(orm::Model::into_domain)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn put_transfer_process(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        edit_model: &EditTransferProcessCommand,
    ) -> Outcome<TransferProcess> {
        let q = orm::Entity::find_by_id(id.to_string()).filter(scope.condition(
            orm::Column::UserId,
            orm::Column::UserRole,
            orm::Column::Visibility,
        ));
        let existing = q
            .one(self.db.as_ref())
            .await
            .map_err(Self::fetch_err)?
            .ok_or_else(|| TransferProcessRepoErrors::TransferProcessNotFound.into_errors())?;

        let mut process = existing.into_domain()?;
        process.apply_edit(edit_model.clone());

        orm::ActiveModel::from_domain(&process)
            .update(self.db.as_ref())
            .await
            .map_err(|e| {
                TransferProcessRepoErrors::ErrorUpdatingTransferProcess(Box::new(e)).into_errors()
            })
            .and_then(orm::Model::into_domain)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_transfer_process(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner> {
        let txn = self.db.begin().await.map_err(|e| {
            TransferProcessRepoErrors::ErrorDeletingTransferProcess(Box::new(e)).into_errors()
        })?;
        let q = orm::Entity::delete_many()
            .filter(orm::Column::Id.eq(id.to_string()))
            .filter(scope.condition(
                orm::Column::UserId,
                orm::Column::UserRole,
                orm::Column::Visibility,
            ));
        let rows = q.exec_with_returning(&txn).await.map_err(|e| {
            TransferProcessRepoErrors::ErrorDeletingTransferProcess(Box::new(e)).into_errors()
        })?;
        let owner = rows
            .into_iter()
            .next()
            .map(|row| row.owner())
            .ok_or_else(|| TransferProcessRepoErrors::TransferProcessNotFound.into_errors())?;

        use crate::data::sea_orm::orm::transfer_identifier as ident_orm;
        ident_orm::Entity::delete_many()
            .filter(ident_orm::Column::TransferProcessId.eq(id.to_string()))
            .exec(&txn)
            .await
            .map_err(|e| {
                TransferProcessRepoErrors::ErrorDeletingTransferProcess(Box::new(e)).into_errors()
            })?;

        txn.commit().await.map_err(|e| {
            TransferProcessRepoErrors::ErrorDeletingTransferProcess(Box::new(e)).into_errors()
        })?;

        Ok(owner)
    }
}
