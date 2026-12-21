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

//! Governance policies in Postgres.

use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, DbErr, EntityTrait, QueryFilter};
use serde_json::Value;
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};
use ymir_data::repo::sea_orm::Executor;

use crate::data::repo::governance::{GovernanceRepoErrors, GovernanceRepoTrait};
use crate::data::sea_orm::orm::governance;
use crate::entities::governance::GovernancePolicy;

pub struct SeaOrmGovernanceRepo {
    db: Executor,
}

impl SeaOrmGovernanceRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn fetch_err(e: DbErr) -> Errors {
        GovernanceRepoErrors::Fetching(Box::new(e)).into_errors()
    }
}

#[async_trait::async_trait]
impl GovernanceRepoTrait for SeaOrmGovernanceRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn get(&self, resource_id: &str) -> Outcome<Option<GovernancePolicy>> {
        Ok(governance::Entity::find_by_id(resource_id)
            .one(&self.db)
            .await
            .map_err(Self::fetch_err)?
            .map(governance::Model::into_domain))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn of_resources(&self, resource_ids: &[String]) -> Outcome<Vec<GovernancePolicy>> {
        let models = governance::Entity::find()
            .filter(governance::Column::ResourceId.is_in(resource_ids.iter().cloned()))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models
            .into_iter()
            .map(governance::Model::into_domain)
            .collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn all(&self) -> Outcome<Vec<GovernancePolicy>> {
        let models = governance::Entity::find()
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models
            .into_iter()
            .map(governance::Model::into_domain)
            .collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn put(&self, resource_id: &str, content: &Value) -> Outcome<GovernancePolicy> {
        let row = governance::ActiveModel {
            resource_id: Set(resource_id.to_string()),
            content: Set(content.clone()),
            version: Set(1),
            updated_at: Set(chrono::Utc::now().into()),
        };
        let upsert = OnConflict::column(governance::Column::ResourceId)
            .update_columns([governance::Column::Content, governance::Column::UpdatedAt])
            .value(
                governance::Column::Version,
                Expr::cust("catalog_governance_policies.version + 1"),
            )
            .to_owned();
        Ok(governance::Entity::insert(row)
            .on_conflict(upsert)
            .exec_with_returning(&self.db)
            .await
            .map_err(|e| GovernanceRepoErrors::Saving(Box::new(e)).into_errors())?
            .into_domain())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete(&self, resource_id: &str) -> Outcome<bool> {
        let deleted = governance::Entity::delete_by_id(resource_id)
            .exec(&self.db)
            .await
            .map_err(|e| GovernanceRepoErrors::Saving(Box::new(e)).into_errors())?;
        Ok(deleted.rows_affected > 0)
    }
}
