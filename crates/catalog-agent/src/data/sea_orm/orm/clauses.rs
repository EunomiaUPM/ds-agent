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

//! `catalog_clauses` rows.

use sea_orm::entity::prelude::*;
use ymir_core::errors::Outcome;

use crate::entities::clauses::CatalogClauses;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "catalog_clauses")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub catalog_id: String,
    pub content: Json,
    pub version: i64,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    pub fn into_domain(self) -> Outcome<CatalogClauses> {
        Ok(CatalogClauses {
            catalog_id: self.catalog_id,
            content: serde_json::from_value(self.content)?,
            version: self.version,
            updated_at: self.updated_at.into(),
        })
    }
}
