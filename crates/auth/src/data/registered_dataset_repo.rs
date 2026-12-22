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

use async_trait::async_trait;
use common_access::registered_dataset::{ActiveModel, Column, Entity, Model};
use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveModelTrait, ColumnTrait, ConnectionTrait, DbErr, EntityTrait, IntoActiveModel,
    QueryFilter, Statement, TransactionTrait,
};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::{UserInfo, SYSTEM_USER_ID};
use ymir_data::repo::sea_orm::SeaOrmRepo;

use super::RegisteredDatasetRepoTrait;

const UPSERT_BATCH_SIZE: usize = 500;

/// Grants whose granted datasets include one the caller sees.
const GRANTS_SEEN_BY: &str = r#"SELECT DISTINCT rr.id FROM resource_requests rr
    CROSS JOIN LATERAL jsonb_array_elements(COALESCE(rr.granted, '[]'::jsonb)) AS g(item)
    JOIN registered_datasets d ON d.id = g.item ->> 'identifier'
    WHERE d.owner_visibility <> 'Private' OR d.owner_user_id = $1
        OR starts_with(d.owner_role, $2)
        OR (d.owner_user_id = $3 AND d.owner_role = $4)"#;

#[async_trait]
impl RegisteredDatasetRepoTrait for SeaOrmRepo<Entity> {
    async fn replace_all(&self, datasets: Vec<Model>) -> Outcome<()> {
        let fail = |e| db_err("Unable to replace the registered datasets", e);
        let txn = self.db().begin().await.map_err(fail)?;
        Entity::delete_many().exec(&txn).await.map_err(fail)?;
        if !datasets.is_empty() {
            Entity::insert_many(datasets.into_iter().map(overwrite))
                .exec(&txn)
                .await
                .map_err(fail)?;
        }
        txn.commit().await.map_err(fail)
    }

    async fn upsert_datasets(&self, datasets: Vec<Model>) -> Outcome<()> {
        if datasets.is_empty() {
            return Ok(());
        }
        if datasets.len() <= UPSERT_BATCH_SIZE {
            return upsert_chunk(self.db(), datasets).await;
        }
        let fail = |e| db_err("Unable to upsert the registered datasets", e);
        let txn = self.db().begin().await.map_err(fail)?;
        let mut iter = datasets.into_iter();
        loop {
            let batch: Vec<_> = iter.by_ref().take(UPSERT_BATCH_SIZE).collect();
            if batch.is_empty() {
                break;
            }
            upsert_chunk(&txn, batch).await?;
        }
        txn.commit().await.map_err(fail)
    }

    async fn delete_datasets(&self, ids: &[String]) -> Outcome<()> {
        if ids.is_empty() {
            return Ok(());
        }
        Entity::delete_many()
            .filter(Column::Id.is_in(ids.iter().cloned()))
            .exec(self.db())
            .await
            .map(|_| ())
            .map_err(|e| db_err("Unable to delete the registered datasets", e))
    }

    async fn get_by_ids(&self, ids: &[String]) -> Outcome<Vec<Model>> {
        Entity::find()
            .filter(Column::Id.is_in(ids.iter().cloned()))
            .all(self.db())
            .await
            .map_err(|e| db_err("Unable to get registered datasets", e))
    }

    async fn get_all(&self) -> Outcome<Vec<Model>> {
        Entity::find()
            .all(self.db())
            .await
            .map_err(|e| db_err("Unable to get registered datasets", e))
    }

    async fn grants_seen_by(&self, user: &UserInfo) -> Outcome<Vec<String>> {
        let fail = |e| db_err("Unable to get the grants of the datasets seen", e);
        let role = user.role().as_str().to_string();
        let values = [
            user.id().into(),
            format!("{role}/").into(),
            SYSTEM_USER_ID.into(),
            role.into(),
        ];
        let statement = Statement::from_sql_and_values(
            self.db().get_database_backend(),
            GRANTS_SEEN_BY,
            values,
        );
        let rows = self.db().query_all(statement).await.map_err(fail)?;
        rows.iter()
            .map(|row| row.try_get::<String>("", "id").map_err(fail))
            .collect()
    }
}

/// Every column set, so an insert writes the whole row.
fn overwrite(model: Model) -> ActiveModel {
    model.into_active_model().reset_all()
}

async fn upsert_chunk(conn: &impl ConnectionTrait, datasets: Vec<Model>) -> Outcome<()> {
    Entity::insert_many(datasets.into_iter().map(overwrite))
        .on_conflict(
            OnConflict::column(Column::Id)
                .update_columns([
                    Column::CatalogId,
                    Column::Location,
                    Column::Requirements,
                    Column::OwnerUserId,
                    Column::OwnerRole,
                    Column::OwnerVisibility,
                    Column::UpdatedAt,
                ])
                .to_owned(),
        )
        .exec_without_returning(conn)
        .await
        .map(|_| ())
        .map_err(|e| db_err("Unable to upsert the registered datasets", e))
}

fn db_err(message: &str, e: DbErr) -> Errors {
    Errors::db(message).with_source(e)
}
