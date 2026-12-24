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

//! A dataset the catalog publishes, registered with the AS (GNAP RS): what a grant can give, what
//! it asks for, and who owns it inside the connector. The table and its repository are auth's.

use chrono::{DateTime, Utc};
#[cfg(feature = "sea-orm")]
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use ymir_core::types::access::{RolePath, Visibility};
use ymir_vc::types::VcType;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(
    feature = "sea-orm",
    derive(DeriveEntityModel),
    sea_orm(table_name = "registered_datasets")
)]
pub struct Model {
    /// The dataset's id, as a granted `dataset` names it in `identifier`.
    #[cfg_attr(feature = "sea-orm", sea_orm(primary_key))]
    pub id: String,
    pub catalog_id: String,
    /// The `<base>/catalog/datasets` it is published under.
    pub location: String,
    /// Credentials it asks of a peer beyond the base.
    #[cfg_attr(feature = "sea-orm", sea_orm(column_type = "JsonBinary"))]
    pub requirements: Vec<VcType>,
    pub owner_user_id: String,
    pub owner_role: RolePath,
    pub owner_visibility: Visibility,
    pub updated_at: DateTime<Utc>,
}

#[cfg(feature = "sea-orm")]
#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

#[cfg(feature = "sea-orm")]
impl ActiveModelBehavior for ActiveModel {}
