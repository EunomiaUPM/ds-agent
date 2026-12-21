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

//! PostgreSQL [`DeliveryTrackerBackendTrait`] adapter over `dataplane_delivery_state`.

use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, Statement};

use crate::proxy::tracker::memory::InMemoryDeliveryTrackerBackend;
use crate::proxy::tracker::{DeliveryTrackerBackendTrait, ReserveOutcome};

pub struct SeaOrmDeliveryTrackerBackend {
    db: DatabaseConnection,
    fallback: InMemoryDeliveryTrackerBackend,
}

impl SeaOrmDeliveryTrackerBackend {
    const RESERVE_SQL: &'static str = r#"
        INSERT INTO dataplane_delivery_state (dataplane_id, finite_slot, consecutive_failures, updated_at)
        VALUES ($1, 'inflight', 0, NOW())
        ON CONFLICT (dataplane_id) DO UPDATE
        SET finite_slot = 'inflight',
            updated_at = NOW()
        WHERE dataplane_delivery_state.finite_slot IS NULL
        RETURNING dataplane_id
    "#;

    const RELEASE_SQL: &'static str = r#"
        UPDATE dataplane_delivery_state
        SET finite_slot = NULL,
            updated_at = NOW()
        WHERE dataplane_id = $1
          AND finite_slot = 'inflight'
    "#;

    const COMPLETE_SQL: &'static str = r#"
        INSERT INTO dataplane_delivery_state (dataplane_id, finite_slot, consecutive_failures, updated_at)
        VALUES ($1, 'done', 0, NOW())
        ON CONFLICT (dataplane_id) DO UPDATE
        SET finite_slot = 'done',
            consecutive_failures = 0,
            updated_at = NOW()
        WHERE dataplane_delivery_state.finite_slot IS DISTINCT FROM 'done'
        RETURNING dataplane_id
    "#;

    const RESET_FAILURES_SQL: &'static str = r#"
        UPDATE dataplane_delivery_state
        SET consecutive_failures = 0,
            updated_at = NOW()
        WHERE dataplane_id = $1
          AND consecutive_failures > 0
    "#;

    const RECORD_FAILURE_SQL: &'static str = r#"
        INSERT INTO dataplane_delivery_state (dataplane_id, finite_slot, consecutive_failures, updated_at)
        VALUES ($1, NULL, 1, NOW())
        ON CONFLICT (dataplane_id) DO UPDATE
        SET consecutive_failures = dataplane_delivery_state.consecutive_failures + 1,
            updated_at = NOW()
        RETURNING consecutive_failures
    "#;

    /// Creates a PostgreSQL-backed delivery tracker with an in-memory resilience fallback.
    pub fn new(db: DatabaseConnection) -> Self {
        Self {
            db,
            fallback: InMemoryDeliveryTrackerBackend::new(),
        }
    }
}

#[async_trait::async_trait]
impl DeliveryTrackerBackendTrait for SeaOrmDeliveryTrackerBackend {
    async fn reserve_finite_slot(&self, dataplane_id: &str) -> ReserveOutcome {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::RESERVE_SQL,
            [sea_orm::Value::from(dataplane_id.to_string())],
        );
        match self.db.query_one(stmt).await {
            Ok(Some(_)) => ReserveOutcome::Reserved,
            Ok(None) => ReserveOutcome::Exhausted,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "postgres reserve_finite_slot failed; falling back to local memory"
                );
                self.fallback.reserve_sync(dataplane_id)
            }
        }
    }

    async fn release_finite_slot(&self, dataplane_id: &str) {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::RELEASE_SQL,
            [sea_orm::Value::from(dataplane_id.to_string())],
        );
        if self.db.execute(stmt).await.is_ok() {
            return;
        }
        self.fallback.release_sync(dataplane_id);
    }

    async fn complete_finite_slot(&self, dataplane_id: &str) -> bool {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::COMPLETE_SQL,
            [sea_orm::Value::from(dataplane_id.to_string())],
        );
        match self.db.query_one(stmt).await {
            Ok(row) => row.is_some(),
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "postgres complete_finite_slot failed; falling back to local memory"
                );
                self.fallback.complete_sync(dataplane_id)
            }
        }
    }

    async fn record_success(&self, dataplane_id: &str) {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::RESET_FAILURES_SQL,
            [sea_orm::Value::from(dataplane_id.to_string())],
        );
        let _ = self.db.execute(stmt).await;
        self.fallback.reset_failures_sync(dataplane_id);
    }

    async fn record_transient_failure(&self, dataplane_id: &str, max_retries: u32) -> bool {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::RECORD_FAILURE_SQL,
            [sea_orm::Value::from(dataplane_id.to_string())],
        );
        match self.db.query_one(stmt).await {
            Ok(Some(row)) => match row.try_get::<i32>("", "consecutive_failures") {
                Ok(count) => u32::try_from(count.max(0)).unwrap_or(0) > max_retries,
                Err(_) => self.fallback.record_failure_sync(dataplane_id, max_retries),
            },
            Ok(None) => self.fallback.record_failure_sync(dataplane_id, max_retries),
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "postgres record_transient_failure failed; falling back to local memory"
                );
                self.fallback.record_failure_sync(dataplane_id, max_retries)
            }
        }
    }
}
