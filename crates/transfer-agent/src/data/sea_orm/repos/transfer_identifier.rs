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

use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use urn::Urn;
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::repo::sea_orm::Executor;

use crate::data::repo::transfer_process_identifier::{
    TransferIdentifierRepoErrors, TransferIdentifierRepoTrait,
};
use crate::data::sea_orm::orm::transfer_identifier;
use crate::entities::transfer_process_identifier::TransferProcessIdentifier;

pub struct SeaOrmTransferIdentifierRepo {
    db: Executor,
}

impl SeaOrmTransferIdentifierRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn db_err(e: sea_orm::DbErr) -> ymir_core::errors::Errors {
        TransferIdentifierRepoErrors::ErrorFetchingTransferIdentifier(Box::new(e)).into_errors()
    }
}

#[async_trait::async_trait]
impl TransferIdentifierRepoTrait for SeaOrmTransferIdentifierRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_identifiers_by_process_id(
        &self,
        process_id: &Urn,
    ) -> Outcome<Vec<TransferProcessIdentifier>> {
        transfer_identifier::Entity::find()
            .filter(transfer_identifier::Column::TransferProcessId.eq(process_id.to_string()))
            .all(&self.db)
            .await
            .map_err(Self::db_err)?
            .into_iter()
            .map(transfer_identifier::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_identifiers_by_batch_process_id(
        &self,
        process_id_batch: &[Urn],
    ) -> Outcome<Vec<TransferProcessIdentifier>> {
        if process_id_batch.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<String> = process_id_batch.iter().map(|u| u.to_string()).collect();
        transfer_identifier::Entity::find()
            .filter(transfer_identifier::Column::TransferProcessId.is_in(ids))
            .all(&self.db)
            .await
            .map_err(Self::db_err)?
            .into_iter()
            .map(transfer_identifier::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get_identifier_by_key(
        &self,
        process_id: &Urn,
        key: &str,
    ) -> Outcome<Option<TransferProcessIdentifier>> {
        transfer_identifier::Entity::find()
            .filter(transfer_identifier::Column::TransferProcessId.eq(process_id.to_string()))
            .filter(transfer_identifier::Column::Key.eq(key))
            .one(&self.db)
            .await
            .map_err(Self::db_err)?
            .map(transfer_identifier::Model::into_domain)
            .transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn upsert_identifier(
        &self,
        process_id: &Urn,
        identifier: &TransferProcessIdentifier,
    ) -> Outcome<TransferProcessIdentifier> {
        let active = transfer_identifier::ActiveModel::from_domain(process_id, identifier);
        // ON CONFLICT (transfer_process_id, key) DO UPDATE SET value = excluded.value
        use sea_orm::sea_query::OnConflict;
        transfer_identifier::Entity::insert(active)
            .on_conflict(
                OnConflict::columns([
                    transfer_identifier::Column::TransferProcessId,
                    transfer_identifier::Column::Key,
                ])
                .update_column(transfer_identifier::Column::Value)
                .to_owned(),
            )
            .exec(&self.db)
            .await
            .map_err(|e| {
                TransferIdentifierRepoErrors::ErrorUpsertingTransferIdentifier(Box::new(e))
                    .into_errors()
            })?;

        self.get_identifier_by_key(process_id, &identifier.key)
            .await?
            .ok_or_else(|| TransferIdentifierRepoErrors::TransferIdentifierNotFound.into_errors())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete_identifier(&self, process_id: &Urn, key: &str) -> Outcome<()> {
        transfer_identifier::Entity::delete_many()
            .filter(transfer_identifier::Column::TransferProcessId.eq(process_id.to_string()))
            .filter(transfer_identifier::Column::Key.eq(key))
            .exec(&self.db)
            .await
            .map_err(|e| {
                TransferIdentifierRepoErrors::ErrorDeletingTransferIdentifier(Box::new(e))
                    .into_errors()
            })?;
        Ok(())
    }
}
