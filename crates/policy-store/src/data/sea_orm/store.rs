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

//! PostgreSQL implementation of [`PolicyGroupStoreTrait`] with atomic `runtime_state` updates.

use std::str::FromStr;

use chrono::Utc;
use policy_api::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, NewCompiledPolicyGroup, PolicyGroupStatus,
    UseReservationOutcome,
};
use policy_api::services::group_store::PolicyGroupStoreTrait;
use sea_orm::{
    ActiveModelTrait, ActiveValue, ColumnTrait, ConnectionTrait, DatabaseBackend, EntityTrait,
    QueryFilter, QueryOrder, Statement, Value as SeaValue,
};
use ymir_core::errors::{Outcome, RepoIntoErrors};
use ymir_data::repo::sea_orm::Executor;

use crate::data::sea_orm::orm::{compiled_policy, compiled_policy_group};
use crate::errors::PolicyStoreRepoErrors;

pub struct SeaOrmPolicyGroupStore {
    db: Executor,
}

impl SeaOrmPolicyGroupStore {
    const BOUNDED_RESERVE_SQL: &'static str = r#"
        WITH current AS (
            SELECT status, COALESCE((runtime_state->>'uses')::bigint, 0) AS uses
            FROM compiled_policy_groups
            WHERE group_id = $1
            FOR UPDATE
        ),
        updated AS (
            UPDATE compiled_policy_groups AS g
            SET runtime_state = jsonb_set(
                    g.runtime_state,
                    '{uses}',
                    to_jsonb(c.uses + 1),
                    true
                ),
                status = CASE WHEN (c.uses + 1) >= $2 THEN 'FULFILLED' ELSE g.status END,
                version = g.version + 1,
                updated_at = NOW()
            FROM current AS c
            WHERE g.group_id = $1
              AND c.status = 'ACTIVE'
              AND c.uses < $2
            RETURNING c.uses AS prev_uses, (c.uses + 1) AS new_uses, g.status AS new_status
        )
        SELECT
            c.status AS cur_status,
            c.uses AS cur_uses,
            u.prev_uses,
            u.new_uses,
            u.new_status
        FROM current AS c
        LEFT JOIN updated AS u ON TRUE
    "#;

    const UNBOUNDED_RESERVE_SQL: &'static str = r#"
        WITH current AS (
            SELECT status, COALESCE((runtime_state->>'uses')::bigint, 0) AS uses
            FROM compiled_policy_groups
            WHERE group_id = $1
            FOR UPDATE
        ),
        updated AS (
            UPDATE compiled_policy_groups AS g
            SET runtime_state = jsonb_set(
                    g.runtime_state,
                    '{uses}',
                    to_jsonb(c.uses + 1),
                    true
                ),
                version = g.version + 1,
                updated_at = NOW()
            FROM current AS c
            WHERE g.group_id = $1
              AND c.status = 'ACTIVE'
            RETURNING c.uses AS prev_uses, (c.uses + 1) AS new_uses, g.status AS new_status
        )
        SELECT
            c.status AS cur_status,
            c.uses AS cur_uses,
            u.prev_uses,
            u.new_uses,
            u.new_status
        FROM current AS c
        LEFT JOIN updated AS u ON TRUE
    "#;

    const REFUND_SQL: &'static str = r#"
        UPDATE compiled_policy_groups
        SET runtime_state = jsonb_set(
                runtime_state,
                '{uses}',
                to_jsonb(GREATEST(COALESCE((runtime_state->>'uses')::bigint, 0) - 1, 0)),
                true
            ),
            status = CASE
                WHEN status = 'FULFILLED'
                 AND (
                     (runtime_state->>'usage_limit') IS NULL
                     OR GREATEST(COALESCE((runtime_state->>'uses')::bigint, 0) - 1, 0)
                        < (runtime_state->>'usage_limit')::bigint
                 )
                THEN 'ACTIVE'
                ELSE status
            END,
            version = version + 1,
            updated_at = NOW()
        WHERE group_id = $1
    "#;

    /// Creates a PostgreSQL policy group store over a pool or active transaction [`Executor`].
    pub fn new(db: impl Into<Executor>) -> Self {
        Self { db: db.into() }
    }

    /// Reads the group's compiled plans ordered by `seq`.
    async fn load_items(&self, group_id: &str) -> Outcome<Vec<CompiledPolicyItem>> {
        let rows = compiled_policy::Entity::find()
            .filter(compiled_policy::Column::GroupId.eq(group_id))
            .order_by_asc(compiled_policy::Column::Seq)
            .all(&self.db)
            .await
            .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?;
        rows.into_iter()
            .map(compiled_policy::Model::into_domain)
            .collect()
    }
}

#[async_trait::async_trait]
impl PolicyGroupStoreTrait for SeaOrmPolicyGroupStore {
    async fn put_group(&self, group: &NewCompiledPolicyGroup) -> Outcome<CompiledPolicyGroup> {
        let existing = compiled_policy_group::Entity::find_by_id(&group.group_id)
            .one(&self.db)
            .await
            .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?;

        // Replace child plan rows and bump `version` when updating an existing group idempotently.
        let saved_header = match existing {
            Some(prev) => {
                let next_version = prev.version + 1;
                compiled_policy::Entity::delete_many()
                    .filter(compiled_policy::Column::GroupId.eq(&group.group_id))
                    .exec(&self.db)
                    .await
                    .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?;
                compiled_policy_group::ActiveModel::from_domain(group, next_version)
                    .update(&self.db)
                    .await
                    .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?
            }
            None => compiled_policy_group::ActiveModel::from_domain(group, 1)
                .insert(&self.db)
                .await
                .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?,
        };

        if !group.policies.is_empty() {
            let mut models = Vec::with_capacity(group.policies.len());
            for item in &group.policies {
                models.push(compiled_policy::ActiveModel::from_domain(
                    &group.group_id,
                    item,
                )?);
            }
            compiled_policy::Entity::insert_many(models)
                .exec(&self.db)
                .await
                .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?;
        }

        let mut sorted = group.policies.clone();
        sorted.sort_by_key(|item| item.seq);
        saved_header.into_domain(sorted)
    }

    async fn get_group(&self, group_id: &str) -> Outcome<Option<CompiledPolicyGroup>> {
        let Some(header) = compiled_policy_group::Entity::find_by_id(group_id)
            .one(&self.db)
            .await
            .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?
        else {
            return Ok(None);
        };
        let items = self.load_items(group_id).await?;
        header.into_domain(items).map(Some)
    }

    async fn set_group_status(&self, group_id: &str, status: PolicyGroupStatus) -> Outcome<()> {
        let Some(row) = compiled_policy_group::Entity::find_by_id(group_id)
            .one(&self.db)
            .await
            .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?
        else {
            return Err(PolicyStoreRepoErrors::GroupNotFound(group_id.to_string()).into_errors());
        };
        let next_version = row.version + 1;
        let mut active: compiled_policy_group::ActiveModel = row.into();
        active.status = ActiveValue::Set(status.as_str().to_string());
        active.version = ActiveValue::Set(next_version);
        active.updated_at = ActiveValue::Set(Utc::now().into());
        active
            .update(&self.db)
            .await
            .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?;
        Ok(())
    }

    async fn delete_group(&self, group_id: &str) -> Outcome<()> {
        compiled_policy_group::Entity::delete_by_id(group_id)
            .exec(&self.db)
            .await
            .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?;
        Ok(())
    }

    async fn reserve_use(
        &self,
        group_id: &str,
        limit: Option<u64>,
    ) -> Outcome<UseReservationOutcome> {
        let stmt = match limit {
            Some(max_uses) => Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                Self::BOUNDED_RESERVE_SQL,
                [
                    SeaValue::from(group_id.to_string()),
                    SeaValue::from(i64::try_from(max_uses).unwrap_or(i64::MAX)),
                ],
            ),
            None => Statement::from_sql_and_values(
                DatabaseBackend::Postgres,
                Self::UNBOUNDED_RESERVE_SQL,
                [SeaValue::from(group_id.to_string())],
            ),
        };
        let Some(row) = self
            .db
            .query_one(stmt)
            .await
            .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?
        else {
            return Err(PolicyStoreRepoErrors::GroupNotFound(group_id.to_string()).into_errors());
        };

        let cur_status_raw: String = row
            .try_get("", "cur_status")
            .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?;
        let cur_uses: i64 = row
            .try_get("", "cur_uses")
            .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?;
        let new_uses: Option<i64> = row
            .try_get("", "new_uses")
            .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?;

        // `new_uses` is `Some` only when the `FOR UPDATE` CTE matched an `ACTIVE` row below `limit`.
        if let Some(new_uses) = new_uses {
            let prev_uses: i64 = row
                .try_get("", "prev_uses")
                .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?;
            let new_status: Option<String> = row
                .try_get("", "new_status")
                .map_err(|e| PolicyStoreRepoErrors::FetchFailed(e.into()).into_errors())?;
            return Ok(UseReservationOutcome::Reserved {
                previous_uses: u64::try_from(prev_uses.max(0)).unwrap_or(0),
                new_uses: u64::try_from(new_uses.max(0)).unwrap_or(0),
                fulfilled: new_status.as_deref() == Some(PolicyGroupStatus::Fulfilled.as_str()),
            });
        }

        let cur_status = PolicyGroupStatus::from_str(&cur_status_raw)?;
        if !cur_status.is_active() {
            Ok(UseReservationOutcome::Inactive { status: cur_status })
        } else {
            Ok(UseReservationOutcome::Exhausted {
                current_uses: u64::try_from(cur_uses.max(0)).unwrap_or(0),
            })
        }
    }

    async fn refund_use(&self, group_id: &str) -> Outcome<()> {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::REFUND_SQL,
            [SeaValue::from(group_id.to_string())],
        );
        self.db
            .execute(stmt)
            .await
            .map_err(|e| PolicyStoreRepoErrors::WriteFailed(e.into()).into_errors())?;
        Ok(())
    }
}
