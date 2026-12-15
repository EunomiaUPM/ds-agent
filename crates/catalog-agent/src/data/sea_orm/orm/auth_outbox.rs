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

//! `catalog_auth_outbox` rows.

use sea_orm::entity::prelude::*;

use crate::entities::auth_projection::AuthProjection;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "catalog_auth_outbox")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub resource_id: String,
    pub requirements: Json,
    pub version: i64,
    pub attempts: i32,
    pub next_attempt_at: DateTimeWithTimeZone,
    pub sent_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    pub fn into_domain(self) -> AuthProjection {
        AuthProjection {
            resource_id: self.resource_id,
            requirements: serde_json::from_value(self.requirements).unwrap_or_default(),
            version: self.version,
            attempts: self.attempts,
            next_attempt_at: self.next_attempt_at.into(),
            sent_at: self.sent_at.map(Into::into),
        }
    }
}
