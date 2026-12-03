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

use sea_orm::entity::prelude::*;
use ymir_core::types::oauth::RolePath;
use ymir_core::types::participants::Visibility;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Deserialize, Serialize)]
#[sea_orm(table_name = "connector_distro_relations")]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub distribution_id: String,
    pub user_id: String,
    pub user_role: RolePath,
    pub visibility: Visibility,
    pub connector_instance_id: String,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::connector_instances::Entity",
        from = "Column::ConnectorInstanceId",
        to = "super::connector_instances::Column::Id"
    )]
    ConnectorInstance,
}

impl Related<super::connector_templates::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ConnectorInstance.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
