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
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::ActiveValue::Set;
use sea_orm::{ColumnTrait, DbErr, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use ymir_core::errors::{Errors, Outcome, RepoIntoErrors};
use ymir_data::repo::sea_orm::Executor;

use crate::data::repo::auth_outbox::{AuthOutboxRepoErrors, AuthOutboxRepoTrait};
use crate::data::sea_orm::orm::auth_outbox;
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
        let row = auth_outbox::ActiveModel {
            resource_id: Set(resource_id.to_string()),
            requirements: Set(serde_json::json!(requirements)),
            version: Set(1),
            attempts: Set(0),
            next_attempt_at: Set(now.into()),
            sent_at: Set(None),
        };
        let upsert = OnConflict::column(auth_outbox::Column::ResourceId)
            .update_columns([
                auth_outbox::Column::Requirements,
                auth_outbox::Column::Attempts,
                auth_outbox::Column::NextAttemptAt,
                auth_outbox::Column::SentAt,
            ])
            .value(
                auth_outbox::Column::Version,
                Expr::cust("catalog_auth_outbox.version + 1"),
            )
            .to_owned();
        Ok(auth_outbox::Entity::insert(row)
            .on_conflict(upsert)
            .exec_with_returning(&self.db)
            .await
            .map_err(Self::save_err)?
            .into_domain())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn due(&self, now: DateTime<Utc>, limit: u64) -> Outcome<Vec<AuthProjection>> {
        let models = auth_outbox::Entity::find()
            .filter(auth_outbox::Column::SentAt.is_null())
            .filter(auth_outbox::Column::NextAttemptAt.lte(now))
            .order_by_asc(auth_outbox::Column::NextAttemptAt)
            .limit(limit)
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models
            .into_iter()
            .map(auth_outbox::Model::into_domain)
            .collect())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn delivered(&self, resource_id: &str, version: i64) -> Outcome<()> {
        auth_outbox::Entity::update_many()
            .col_expr(auth_outbox::Column::SentAt, Expr::value(Utc::now()))
            .filter(auth_outbox::Column::ResourceId.eq(resource_id))
            .filter(auth_outbox::Column::Version.eq(version))
            .exec(&self.db)
            .await
            .map_err(Self::save_err)?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn failed(&self, resource_id: &str, version: i64, next: DateTime<Utc>) -> Outcome<()> {
        auth_outbox::Entity::update_many()
            .col_expr(
                auth_outbox::Column::Attempts,
                Expr::cust("catalog_auth_outbox.attempts + 1"),
            )
            .col_expr(auth_outbox::Column::NextAttemptAt, Expr::value(next))
            .filter(auth_outbox::Column::ResourceId.eq(resource_id))
            .filter(auth_outbox::Column::Version.eq(version))
            .exec(&self.db)
            .await
            .map_err(Self::save_err)?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn requirements(&self, resource_ids: &[String]) -> Outcome<HashMap<String, Vec<String>>> {
        let models = auth_outbox::Entity::find()
            .filter(auth_outbox::Column::ResourceId.is_in(resource_ids.iter().cloned()))
            .all(&self.db)
            .await
            .map_err(Self::fetch_err)?;
        Ok(models
            .into_iter()
            .map(auth_outbox::Model::into_domain)
            .map(|p| (p.resource_id, p.requirements))
            .collect())
    }
}
