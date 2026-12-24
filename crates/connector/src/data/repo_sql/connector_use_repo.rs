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

use sea_orm::sea_query::OnConflict;
use sea_orm::{ActiveValue, ColumnTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, SqlErr};
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};
use ymir_data::repo::sea_orm::Executor;

use crate::data::entities::connector_instance_uses::{ActiveModel, Column, Entity};
use crate::data::repo_traits::connector_repo_errors::ConnectorInstanceRepoErrors;
use crate::data::repo_traits::connector_use_repo::ConnectorUseRepoTrait;

pub struct ConnectorUseRepoForSql {
    db: Executor,
}

impl ConnectorUseRepoForSql {
    pub fn new(db: impl Into<Executor>) -> Self {
        Self { db: db.into() }
    }

    fn failed(err: DbErr) -> Errors {
        match err.sql_err() {
            Some(SqlErr::ForeignKeyConstraintViolation(_)) => {
                ConnectorInstanceRepoErrors::InstanceNotFound
            }
            _ => ConnectorInstanceRepoErrors::ErrorKeepingUse(err.to_string()),
        }
        .into_errors()
    }
}

#[async_trait::async_trait]
impl ConnectorUseRepoTrait for ConnectorUseRepoForSql {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn start(&self, instance: &str, transfer: &str) -> Outcome<()> {
        let used = ActiveModel {
            connector_instance_id: ActiveValue::Set(instance.to_string()),
            transfer_id: ActiveValue::Set(transfer.to_string()),
            started_at: ActiveValue::Set(chrono::Utc::now().into()),
        };
        let once = OnConflict::columns([Column::ConnectorInstanceId, Column::TransferId])
            .do_nothing()
            .to_owned();
        Entity::insert(used)
            .on_conflict(once)
            .exec_without_returning(&self.db)
            .await
            .map_err(Self::failed)?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn end(&self, instance: &str, transfer: &str) -> Outcome<()> {
        Entity::delete_by_id((instance.to_string(), transfer.to_string()))
            .exec(&self.db)
            .await
            .map_err(Self::failed)?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn count(&self, instance: &str) -> Outcome<u64> {
        Entity::find()
            .filter(Column::ConnectorInstanceId.eq(instance))
            .count(&self.db)
            .await
            .map_err(Self::failed)
    }
}
