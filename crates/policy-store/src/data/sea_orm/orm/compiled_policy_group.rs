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

//! SeaORM entity for `compiled_policy_groups`.

use std::str::FromStr;

use chrono::Utc;
use policy_spi::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, NewCompiledPolicyGroup, PolicyFamily,
    PolicyGroupStatus,
};
use sea_orm::entity::prelude::*;
use sea_orm::ActiveValue;
use ymir_core::errors::{Outcome, RepoIntoErrors};

use crate::errors::PolicyStoreRepoErrors;

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "compiled_policy_groups")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub group_id: String,
    pub family: String,
    pub status: String,
    pub assigner: Option<String>,
    pub assignee: Option<String>,
    pub signed_at: Option<DateTimeWithTimeZone>,
    pub valid_from: Option<DateTimeWithTimeZone>,
    pub valid_until: Option<DateTimeWithTimeZone>,
    #[sea_orm(column_type = "JsonBinary")]
    pub runtime_state: Json,
    pub version: i64,
    pub updated_at: DateTimeWithTimeZone,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::compiled_policy::Entity")]
    Policies,
}

impl Related<super::compiled_policy::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Policies.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    /// Converts the persisted header row and ordered child plans into a domain [`CompiledPolicyGroup`].
    pub(crate) fn into_domain(
        self,
        policies: Vec<CompiledPolicyItem>,
    ) -> Outcome<CompiledPolicyGroup> {
        let family = match self.family.as_str() {
            "governance" => PolicyFamily::Governance,
            "contract" => PolicyFamily::Contract,
            other => {
                return Err(PolicyStoreRepoErrors::CorruptData(format!(
                    "unknown policy family '{other}'"
                ))
                .into_errors())
            }
        };
        let status = PolicyGroupStatus::from_str(&self.status)?;
        Ok(CompiledPolicyGroup {
            group_id: self.group_id,
            family,
            status,
            assigner: self.assigner,
            assignee: self.assignee,
            signed_at: self.signed_at.map(|t| t.with_timezone(&Utc)),
            valid_from: self.valid_from.map(|t| t.with_timezone(&Utc)),
            valid_until: self.valid_until.map(|t| t.with_timezone(&Utc)),
            runtime_state: self.runtime_state,
            version: self.version,
            updated_at: self.updated_at.with_timezone(&Utc),
            policies,
        })
    }
}

impl ActiveModel {
    /// Maps a [`NewCompiledPolicyGroup`] into an `ActiveModel` stamped with `version` and `NOW()`.
    pub(crate) fn from_domain(group: &NewCompiledPolicyGroup, version: i64) -> Self {
        let now = Utc::now().into();
        Self {
            group_id: ActiveValue::Set(group.group_id.clone()),
            family: ActiveValue::Set(group.family.name().to_string()),
            status: ActiveValue::Set(group.status.as_str().to_string()),
            assigner: ActiveValue::Set(group.assigner.clone()),
            assignee: ActiveValue::Set(group.assignee.clone()),
            signed_at: ActiveValue::Set(group.signed_at.map(Into::into)),
            valid_from: ActiveValue::Set(group.valid_from.map(Into::into)),
            valid_until: ActiveValue::Set(group.valid_until.map(Into::into)),
            runtime_state: ActiveValue::Set(group.runtime_state.clone()),
            version: ActiveValue::Set(version),
            updated_at: ActiveValue::Set(now),
        }
    }
}
