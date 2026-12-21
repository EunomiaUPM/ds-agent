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

//! PostgreSQL [`LeaseBackendTrait`] adapter over `dataplane_kafka_leases`, using `NOW()` on the DB
//! server so replica clock skew cannot cause split-brain ownership.

use sea_orm::{ConnectionTrait, DatabaseBackend, DatabaseConnection, Statement};

use crate::relay::lease::{LeaseBackendTrait, LeaseRenewOutcome};

pub struct SeaOrmLeaseBackend {
    db: DatabaseConnection,
}

impl SeaOrmLeaseBackend {
    const ACQUIRE_SQL: &'static str = r#"
        INSERT INTO dataplane_kafka_leases (dataplane_id, owner_token, expires_at)
        VALUES ($1, $2, NOW() + ($3 * INTERVAL '1 millisecond'))
        ON CONFLICT (dataplane_id) DO UPDATE
        SET owner_token = EXCLUDED.owner_token,
            expires_at = EXCLUDED.expires_at
        WHERE dataplane_kafka_leases.expires_at <= NOW()
           OR dataplane_kafka_leases.owner_token = EXCLUDED.owner_token
        RETURNING dataplane_id
    "#;

    const RENEW_SQL: &'static str = r#"
        UPDATE dataplane_kafka_leases
        SET expires_at = NOW() + ($3 * INTERVAL '1 millisecond')
        WHERE dataplane_id = $1
          AND owner_token = $2
          AND expires_at > NOW()
        RETURNING dataplane_id
    "#;

    const RELEASE_SQL: &'static str = r#"
        DELETE FROM dataplane_kafka_leases
        WHERE dataplane_id = $1
          AND owner_token = $2
    "#;

    /// Creates a PostgreSQL lease backend over `db`.
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// Clamps `ttl_ms` into a signed SQL `BIGINT` multiplier for `INTERVAL '1 millisecond'`.
    fn ttl_value(ttl_ms: u64) -> sea_orm::Value {
        sea_orm::Value::from(i64::try_from(ttl_ms).unwrap_or(i64::MAX))
    }
}

#[async_trait::async_trait]
impl LeaseBackendTrait for SeaOrmLeaseBackend {
    async fn acquire(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> bool {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::ACQUIRE_SQL,
            [
                sea_orm::Value::from(dataplane_id.to_string()),
                sea_orm::Value::from(owner_token.to_string()),
                Self::ttl_value(ttl_ms),
            ],
        );
        match self.db.query_one(stmt).await {
            Ok(row) => row.is_some(),
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "postgres kafka lease acquire failed; failing closed to prevent split-brain"
                );
                false
            }
        }
    }

    async fn renew(&self, dataplane_id: &str, owner_token: &str, ttl_ms: u64) -> LeaseRenewOutcome {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::RENEW_SQL,
            [
                sea_orm::Value::from(dataplane_id.to_string()),
                sea_orm::Value::from(owner_token.to_string()),
                Self::ttl_value(ttl_ms),
            ],
        );
        match self.db.query_one(stmt).await {
            Ok(Some(_)) => LeaseRenewOutcome::Renewed,
            Ok(None) => LeaseRenewOutcome::LostOwnership,
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    dataplane_id,
                    "postgres kafka lease renew failed"
                );
                LeaseRenewOutcome::BackendError
            }
        }
    }

    async fn release(&self, dataplane_id: &str, owner_token: &str) {
        let stmt = Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            Self::RELEASE_SQL,
            [
                sea_orm::Value::from(dataplane_id.to_string()),
                sea_orm::Value::from(owner_token.to_string()),
            ],
        );
        if let Err(e) = self.db.execute(stmt).await {
            tracing::warn!(
                error = %e,
                dataplane_id,
                "postgres kafka lease release failed"
            );
        }
    }
}
