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

use ymir_data::repo::sea_orm::OwnerScopeExt;
use ymir_oauth::{OwnedTrait, Owner, OwnerScope};

use crate::data::repo::transfer_process::{TransferProcessRepoErrors, TransferProcessRepoTrait};
use crate::data::sea_orm::orm;
use crate::data::sea_orm::orm::OrmCodec;
use crate::entities::commands::{EditTransferProcessCommand, NewTransferProcessCommand};
use crate::entities::filters::TransferProcessFilter;
use crate::entities::transfer_process::TransferProcess;
use sea_orm::ActiveValue::NotSet;
use sea_orm::{ActiveModelTrait, ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter};
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_core::utils::parse_urn;
use ymir_data::paginated_spec::{Cursor, SelectCursorExt};
use ymir_data::paginated_spec::{Page, Sort};
use ymir_data::repo::sea_orm::Executor;

pub struct SeaOrmTransferProcessRepo {
    db: Executor,
}

impl SeaOrmTransferProcessRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn fetch_err(e: sea_orm::DbErr) -> ymir_core::errors::Errors {
        TransferProcessRepoErrors::ErrorFetchingTransferProcess(Box::new(e)).into_errors()
    }

    fn apply_base_filters(
        mut q: sea_orm::Select<orm::transfer_process::Entity>,
        scope: &OwnerScope,
        filters: &TransferProcessFilter,
    ) -> sea_orm::Select<orm::transfer_process::Entity> {
        q = q.filter(scope.condition(
            orm::transfer_process::Column::UserId,
            orm::transfer_process::Column::UserRole,
            orm::transfer_process::Column::Visibility,
        ));
        if let Some(user_id) = &filters.user_id {
            q = q.filter(orm::transfer_process::Column::UserId.eq(user_id.as_str()));
        }
        if let Some(protocol) = &filters.protocol {
            q = q.filter(orm::transfer_process::Column::Protocol.eq(OrmCodec::ser_enum(protocol)));
        }
        if let Some(state) = &filters.state {
            let state_str = state.0.as_str();
            let upper = state_str.to_uppercase();
            q = q.filter(
                orm::transfer_process::Column::ProtocolState
                    .eq(state_str)
                    .or(orm::transfer_process::Column::ProtocolState.eq(upper.as_str())),
            );
        }
        if let Some(role) = &filters.role {
            q = q.filter(orm::transfer_process::Column::Role.eq(OrmCodec::ser_enum(role)));
        }
        if let Some(agreement_id) = &filters.agreement_id {
            q = q.filter(orm::transfer_process::Column::AgreementId.eq(agreement_id.to_string()));
        }
        if let Some(peer) = &filters.peer_participant_id {
            q = q.filter(orm::transfer_process::Column::PeerParticipantId.eq(peer.to_string()));
        }
        if let Some(after) = filters.created_after {
            q = q.filter(orm::transfer_process::Column::CreatedAt.gt(after));
        }
        if let Some(before) = filters.created_before {
            q = q.filter(orm::transfer_process::Column::CreatedAt.lt(before));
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
        if let Some(cursor) = &page.cursor {
            Cursor::decode(cursor)
                .map_err(|_| TransferProcessRepoErrors::InvalidCursor.into_errors())?;
        }
        let q = Self::apply_base_filters(orm::transfer_process::Entity::find(), scope, filters);
        let time_col = match sort {
            Sort::UpdatedAtAsc | Sort::UpdatedAtDesc => orm::transfer_process::Column::UpdatedAt,
            _ => orm::transfer_process::Column::CreatedAt,
        };
        let q = q.apply_cursor_pagination_with_tie_break(
            page,
            sort,
            time_col,
            orm::transfer_process::Column::Id,
        );

        q.all(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .into_iter()
            .map(orm::transfer_process::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count_transfer_processes(
        &self,
        scope: &OwnerScope,
        filters: &TransferProcessFilter,
    ) -> Outcome<u64> {
        Self::apply_base_filters(orm::transfer_process::Entity::find(), scope, filters)
            .count(&self.db)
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
        let q = orm::transfer_process::Entity::find()
            .filter(orm::transfer_process::Column::Id.is_in(id_strings))
            .filter(scope.condition(
                orm::transfer_process::Column::UserId,
                orm::transfer_process::Column::UserRole,
                orm::transfer_process::Column::Visibility,
            ));
        q.all(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .into_iter()
            .map(orm::transfer_process::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_transfer_process_by_id(
        &self,
        scope: &OwnerScope,
        id: &Urn,
    ) -> Outcome<Option<TransferProcess>> {
        let q = orm::transfer_process::Entity::find_by_id(id.to_string()).filter(scope.condition(
            orm::transfer_process::Column::UserId,
            orm::transfer_process::Column::UserRole,
            orm::transfer_process::Column::Visibility,
        ));
        q.one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(orm::transfer_process::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_transfer_process_by_key_value(
        &self,
        scope: &OwnerScope,
        value: &str,
    ) -> Outcome<Option<TransferProcess>> {
        use crate::data::sea_orm::orm::transfer_identifier;

        // Pids are global: find the identifier whoever owns it, then the process in `scope`.
        let ident = transfer_identifier::Entity::find()
            .filter(transfer_identifier::Column::Value.eq(value))
            .one(&self.db)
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
        orm::transfer_process::ActiveModel::from_cmd(cmd)?
            .insert(&self.db)
            .await
            .map_err(|e| {
                TransferProcessRepoErrors::ErrorCreatingTransferProcess(Box::new(e)).into_errors()
            })
            .and_then(orm::transfer_process::Model::into_domain)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn put_transfer_process(
        &self,
        scope: &OwnerScope,
        id: &Urn,
        edit_model: &EditTransferProcessCommand,
    ) -> Outcome<TransferProcess> {
        let q = orm::transfer_process::Entity::find_by_id(id.to_string()).filter(scope.condition(
            orm::transfer_process::Column::UserId,
            orm::transfer_process::Column::UserRole,
            orm::transfer_process::Column::Visibility,
        ));
        let existing = q
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .ok_or_else(|| TransferProcessRepoErrors::TransferProcessNotFound.into_errors())?;

        let expected_version = existing.version;
        let mut process = existing.into_domain()?;
        process.apply_edit(edit_model.clone());

        let mut active = orm::transfer_process::ActiveModel::from_domain(&process);
        active.id = NotSet;
        active.created_at = NotSet;

        let res = orm::transfer_process::Entity::update_many()
            .set(active)
            .filter(orm::transfer_process::Column::Id.eq(id.to_string()))
            .filter(orm::transfer_process::Column::Version.eq(expected_version))
            .exec(&self.db)
            .await
            .map_err(|e| {
                TransferProcessRepoErrors::ErrorUpdatingTransferProcess(Box::new(e)).into_errors()
            })?;

        if res.rows_affected == 0 {
            return Err(TransferProcessRepoErrors::VersionConflict.into_errors());
        }
        Ok(process)
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_transfer_process(&self, scope: &OwnerScope, id: &Urn) -> Outcome<Owner> {
        let q = orm::transfer_process::Entity::delete_many()
            .filter(orm::transfer_process::Column::Id.eq(id.to_string()))
            .filter(scope.condition(
                orm::transfer_process::Column::UserId,
                orm::transfer_process::Column::UserRole,
                orm::transfer_process::Column::Visibility,
            ));
        let rows = q.exec_with_returning(&self.db).await.map_err(|e| {
            TransferProcessRepoErrors::ErrorDeletingTransferProcess(Box::new(e)).into_errors()
        })?;
        let owner = rows
            .into_iter()
            .next()
            .map(|row| row.owner())
            .ok_or_else(|| TransferProcessRepoErrors::TransferProcessNotFound.into_errors())?;

        use crate::data::sea_orm::orm::transfer_identifier;
        transfer_identifier::Entity::delete_many()
            .filter(transfer_identifier::Column::TransferProcessId.eq(id.to_string()))
            .exec(&self.db)
            .await
            .map_err(|e| {
                TransferProcessRepoErrors::ErrorDeletingTransferProcess(Box::new(e)).into_errors()
            })?;

        Ok(owner)
    }
}
