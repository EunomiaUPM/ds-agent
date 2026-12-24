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

//! Which transfers use an instance, as whoever runs them said.

use sea_orm::entity::prelude::*;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "connector_instance_uses")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub connector_instance_id: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub transfer_id: String,
    pub started_at: DateTimeWithTimeZone,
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

impl ActiveModelBehavior for ActiveModel {}
