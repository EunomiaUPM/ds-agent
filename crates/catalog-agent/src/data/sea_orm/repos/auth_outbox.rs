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

//! The auth outbox in Postgres.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use common::db::Executor;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, DbErr, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};

use crate::data::repo::auth_outbox::{AuthOutboxRepoErrors, AuthOutboxRepoTrait};
use crate::data::sea_orm::orm::auth_outbox as orm;
use crate::entities::auth_projection::AuthProjection;

pub struct SeaOrmAuthOutboxRepo {
    db: Executor,
}

impl SeaOrmAuthOutboxRepo {
    pub fn new(db: Executor) -> Self {
        Self { db }
    }

    fn fetch_err(e: DbErr) -> Errors {
        AuthOutboxRepoErrors::Fetching(Box::new(e)).into_errors()
    }

    fn save_err(e: DbErr) -> Errors {
        AuthOutboxRepoErrors::Saving(Box::new(e)).into_errors()
    }
}

#[async_trait::async_trait]
impl AuthOutboxRepoTrait for SeaOrmAuthOutboxRepo {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn enqueue(&self, resource_id: &str, requirements: &[String]) -> Outcome<AuthProjection> {
        let now = Utc::now();
        let row = orm::ActiveModel {
            resource_id: Set(resource_id.to_string()),
            requirements: Set(serde_json::json!(requirements)),
            version: Set(1),
            attempts: Set(0),
            next_attempt_at: Set(now.into()),
            sent_at: Set(None),
        };
        let upsert = OnConflict::column(orm::Column::ResourceId)
            .update_columns([
                orm::Column::Requirements,
                orm::Column::Attempts,
                orm::Column::NextAttemptAt,
                orm::Column::SentAt,
            ])
            .value(
                orm::Column::Version,
                Expr::cust("catalog_auth_outbox.version + 1"),
            )
            .to_owned();
        Ok(orm::Entity::insert(row)
            .on_conflict(upsert)
            .exec_with_returning(&self.db)
            .await
            .map_err(Self::save_err)?
            .into_domain())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn due(&self, now: DateTime<Utc>, limit: u64) -> Outcome<Vec<AuthProjection>> {
        let models = orm::Entity::find()
            .filter(orm::Column::SentAt.is_null())
            .filter(orm::Column::NextAttemptAt.lte(now))
            .order_by_asc(orm::Column::NextAttemptAt)
            .limit(limit)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models.into_iter().map(orm::Model::into_domain).collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delivered(&self, resource_id: &str, version: i64) -> Outcome<()> {
        orm::Entity::update_many()
            .col_expr(orm::Column::SentAt, Expr::value(Utc::now()))
            .filter(orm::Column::ResourceId.eq(resource_id))
            .filter(orm::Column::Version.eq(version))
            .exec(&self.db)
            .await
            .map_err(Self::save_err)?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn failed(&self, resource_id: &str, version: i64, next: DateTime<Utc>) -> Outcome<()> {
        orm::Entity::update_many()
            .col_expr(
                orm::Column::Attempts,
                Expr::cust("catalog_auth_outbox.attempts + 1"),
            )
            .col_expr(orm::Column::NextAttemptAt, Expr::value(next))
            .filter(orm::Column::ResourceId.eq(resource_id))
            .filter(orm::Column::Version.eq(version))
            .exec(&self.db)
            .await
            .map_err(Self::save_err)?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn requirements(&self, resource_ids: &[String]) -> Outcome<HashMap<String, Vec<String>>> {
        let models = orm::Entity::find()
            .filter(orm::Column::ResourceId.is_in(resource_ids.iter().cloned()))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models
            .into_iter()
            .map(orm::Model::into_domain)
            .map(|p| (p.resource_id, p.requirements))
            .collect())
    }
}
