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

//! SeaORM entity for `compiled_policies`.

use std::sync::Arc;

use policy_spi::compiled::CompiledPolicy;
use policy_spi::entities::CompiledPolicyItem;
use sea_orm::entity::prelude::*;
use sea_orm::ActiveValue;
use uuid::Uuid;
use ymir_core::errors::{Outcome, RepoIntoErrors};

use crate::errors::PolicyStoreRepoErrors;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "compiled_policies")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: Uuid,
    pub group_id: String,
    pub seq: i32,
    pub source_id: String,
    pub engine: String,
    #[sea_orm(column_type = "JsonBinary")]
    pub plan: Json,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::compiled_policy_group::Entity",
        from = "Column::GroupId",
        to = "super::compiled_policy_group::Column::GroupId",
        on_delete = "Cascade"
    )]
    Group,
}

impl Related<super::compiled_policy_group::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Group.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// Deserializes the stored JSONB `plan` column back into a [`CompiledPolicyItem`].
    pub(crate) fn into_domain(self) -> Outcome<CompiledPolicyItem> {
        let compiled: CompiledPolicy = serde_json::from_value(self.plan).map_err(|e| {
            PolicyStoreRepoErrors::CorruptData(format!(
                "failed to deserialize compiled policy plan '{}': {e}",
                self.source_id
            ))
            .into_errors()
        })?;
        Ok(CompiledPolicyItem {
            seq: self.seq,
            source_id: self.source_id,
            engine: self.engine,
            plan: Arc::new(compiled),
        })
    }
}

impl ActiveModel {
    /// Serializes a [`CompiledPolicyItem`] into a new `compiled_policies` child row.
    pub(crate) fn from_domain(group_id: &str, item: &CompiledPolicyItem) -> Outcome<Self> {
        let plan = serde_json::to_value(&*item.plan).map_err(|e| {
            PolicyStoreRepoErrors::CorruptData(format!(
                "failed to serialize compiled policy plan '{}': {e}",
                item.source_id
            ))
            .into_errors()
        })?;
        Ok(Self {
            id: ActiveValue::Set(Uuid::new_v4()),
            group_id: ActiveValue::Set(group_id.to_string()),
            seq: ActiveValue::Set(item.seq),
            source_id: ActiveValue::Set(item.source_id.clone()),
            engine: ActiveValue::Set(item.engine.clone()),
            plan: ActiveValue::Set(plan),
        })
    }
}
