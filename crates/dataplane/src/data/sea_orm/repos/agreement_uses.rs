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

//! Agreement uses over SeaORM.

use std::sync::Arc;

use chrono::Utc;
use sea_orm::sea_query::{Expr, OnConflict};
use sea_orm::{ActiveValue, DatabaseConnection, EntityTrait};
use ymir_core::errors::{Errors, Outcome};

use crate::data::repo::agreement_uses::AgreementUsesRepoTrait;
use crate::data::sea_orm::orm::agreement_uses::{ActiveModel, Column, Entity};

pub struct AgreementUsesRepoForSql {
    db: Arc<DatabaseConnection>,
}

impl AgreementUsesRepoForSql {
    pub fn new(db: Arc<DatabaseConnection>) -> Self {
        Self { db }
    }

    fn failed(e: sea_orm::DbErr) -> Errors {
        Errors::db(format!("agreement uses: {e}")).with_source(e)
    }
}

#[async_trait::async_trait]
impl AgreementUsesRepoTrait for AgreementUsesRepoForSql {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn uses(&self, agreement_id: &str) -> Outcome<Option<u64>> {
        let row = Entity::find_by_id(agreement_id.to_string())
            .one(self.db.as_ref())
            .await
            .map_err(Self::failed)?;
        Ok(row.map(|r| r.uses.max(0) as u64))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn save(&self, agreement_id: &str, uses: u64, limit: Option<u64>) -> Outcome<()> {
        let row = ActiveModel {
            agreement_id: ActiveValue::Set(agreement_id.to_string()),
            uses: ActiveValue::Set(uses as i64),
            usage_limit: ActiveValue::Set(limit.map(|l| l as i64)),
            updated_at: ActiveValue::Set(Utc::now().into()),
        };
        // A replica with an older count never lowers the saved one.
        let conflict = OnConflict::column(Column::AgreementId)
            .value(
                Column::Uses,
                Expr::cust("GREATEST(dataplane_agreement_uses.uses, excluded.uses)"),
            )
            .update_columns([Column::UsageLimit, Column::UpdatedAt])
            .to_owned();
        Entity::insert(row)
            .on_conflict(conflict)
            .exec(self.db.as_ref())
            .await
            .map_err(Self::failed)?;
        Ok(())
    }
}
