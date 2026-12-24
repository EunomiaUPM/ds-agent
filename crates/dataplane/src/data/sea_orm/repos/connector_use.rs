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

//! Repository of the connector instances in use.

use std::str::FromStr;
use std::sync::Arc;

use sea_orm::sea_query::OnConflict;
use sea_orm::{
    ActiveValue, ColumnTrait, Condition, DatabaseConnection, DbErr, EntityTrait, JoinType,
    QueryFilter, QuerySelect, RelationTrait,
};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

use crate::data::repo::connector_use::{ConnectorUse, ConnectorUseRepoTrait};
use crate::data::sea_orm::orm::connector_uses::{ActiveModel, Column, Entity, Model, Relation};
use crate::data::sea_orm::orm::dataplane_transfers::{self, TransferState};

pub struct ConnectorUseRepoForSql {
    db: Arc<DatabaseConnection>,
}

impl ConnectorUseRepoForSql {
    pub fn new(db: Arc<DatabaseConnection>) -> Self {
        Self { db }
    }

    fn failed(err: DbErr) -> Errors {
        Errors::db("connector instances in use").with_source(err)
    }

    fn read(model: &Model) -> Outcome<ConnectorUse> {
        Ok(ConnectorUse {
            transfer: Urn::from_str(&model.transfer_id)?,
            instance: Urn::from_str(&model.connector_instance_id)?,
        })
    }
}

#[async_trait::async_trait]
impl ConnectorUseRepoTrait for ConnectorUseRepoForSql {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn keep(&self, used: &ConnectorUse) -> Outcome<()> {
        let kept = ActiveModel {
            transfer_id: ActiveValue::Set(used.transfer.to_string()),
            connector_instance_id: ActiveValue::Set(used.instance.to_string()),
        };
        let once = OnConflict::column(Column::TransferId)
            .do_nothing()
            .to_owned();
        Entity::insert(kept)
            .on_conflict(once)
            .exec_without_returning(self.db.as_ref())
            .await
            .map_err(Self::failed)?;
        Ok(())
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn of_transfer(&self, transfer: &Urn) -> Outcome<Option<ConnectorUse>> {
        let kept = Entity::find_by_id(transfer.to_string())
            .one(self.db.as_ref())
            .await
            .map_err(Self::failed)?;
        kept.as_ref().map(Self::read).transpose()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn ended(&self, limit: u64) -> Outcome<Vec<ConnectorUse>> {
        let over = Condition::any()
            .add(dataplane_transfers::Column::Id.is_null())
            .add(dataplane_transfers::Column::State.eq(TransferState::Terminated));
        let kept = Entity::find()
            .join(JoinType::LeftJoin, Relation::Transfer.def())
            .filter(over)
            .limit(limit)
            .all(self.db.as_ref())
            .await
            .map_err(Self::failed)?;
        kept.iter().map(Self::read).collect()
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn forget(&self, transfer: &Urn) -> Outcome<()> {
        Entity::delete_by_id(transfer.to_string())
            .exec(self.db.as_ref())
            .await
            .map_err(Self::failed)?;
        Ok(())
    }
}
