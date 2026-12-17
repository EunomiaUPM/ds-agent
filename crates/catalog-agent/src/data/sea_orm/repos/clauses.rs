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

//! Catalog clauses in Postgres.

use common::db::Executor;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use ymir_core::errors::{Outcome, RepoIntoErrors};

use crate::data::repo::clauses::{ClauseRepoErrors, ClauseRepoTrait};
use crate::data::sea_orm::orm::clauses as orm;
use crate::entities::clauses::{CatalogClauses, ClauseRules};

pub struct SeaOrmClauseRepo {
    db: Executor,
}

impl SeaOrmClauseRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }
}

#[async_trait::async_trait]
impl ClauseRepoTrait for SeaOrmClauseRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn of_catalogs(&self, catalog_ids: &[String]) -> Outcome<Vec<CatalogClauses>> {
        orm::Entity::find()
            .filter(orm::Column::CatalogId.is_in(catalog_ids.iter().cloned()))
            .all(&self.db)
            .await
            .map_err(|e| ClauseRepoErrors::Fetching(Box::new(e)).into_errors())?
            .into_iter()
            .map(orm::Model::into_domain)
            .collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn put(&self, catalog_id: &str, content: &ClauseRules) -> Outcome<CatalogClauses> {
        let row = orm::ActiveModel {
            catalog_id: Set(catalog_id.to_string()),
            content: Set(serde_json::to_value(content)?),
            version: Set(1),
            updated_at: Set(chrono::Utc::now().into()),
        };
        let upsert = OnConflict::column(orm::Column::CatalogId)
            .update_columns([orm::Column::Content, orm::Column::UpdatedAt])
            .value(
                orm::Column::Version,
                Expr::cust("catalog_clauses.version + 1"),
            )
            .to_owned();
        orm::Entity::insert(row)
            .on_conflict(upsert)
            .exec_with_returning(&self.db)
            .await
            .map_err(|e| ClauseRepoErrors::Saving(Box::new(e)).into_errors())?
            .into_domain()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delete(&self, catalog_id: &str) -> Outcome<bool> {
        let deleted = orm::Entity::delete_by_id(catalog_id)
            .exec(&self.db)
            .await
            .map_err(|e| ClauseRepoErrors::Saving(Box::new(e)).into_errors())?;
        Ok(deleted.rows_affected > 0)
    }
}
