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

//! Process identifiers table (pids under their keys).

use sea_orm::ActiveValue;
use ymir_oauth::Owner;
use ymir_core::types::oauth::RolePath;
use ymir_core::types::participants::Visibility;
use sea_orm::{
    ActiveModelBehavior, DeriveEntityModel, DerivePrimaryKey, DeriveRelation, EntityTrait,
    EnumIter, PrimaryKeyTrait, Related, RelationDef, RelationTrait,
};
use serde::{Deserialize, Serialize};
use urn::{Urn, UrnBuilder};

/// One identifier of a process, such as its `consumerPid`, stored under its key.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "negotiation_agent_identifiers")]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub user_id: String,
    pub user_role: RolePath,
    pub visibility: Visibility,
    pub negotiation_agent_process_id: String,
    pub id_key: String,
    pub id_value: Option<String>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::negotiation_process::Entity",
        from = "Column::NegotiationAgentProcessId",
        to = "super::negotiation_process::Column::Id",
        on_delete = "Cascade"
    )]
    Process,
}

impl Related<super::negotiation_process::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Process.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

ymir_oauth::impl_owned!(Model);

#[derive(Clone)]
pub struct NewNegotiationIdentifierModel {
    pub id: Option<Urn>,
    pub owner: Owner,
    pub negotiation_agent_process_id: Urn,
    pub id_key: String,
    pub id_value: Option<String>,
}

impl From<NewNegotiationIdentifierModel> for ActiveModel {
    fn from(dto: NewNegotiationIdentifierModel) -> Self {
        let new_urn = UrnBuilder::new(
            "negotiation-process-identifier",
            uuid::Uuid::new_v4().to_string().as_str(),
        )
        .build()
        .expect("UrnBuilder failed");
        Self {
            id: ActiveValue::Set(dto.id.unwrap_or(new_urn).to_string()),
            user_id: ActiveValue::Set(dto.owner.user_id.clone()),
            user_role: ActiveValue::Set(dto.owner.role.clone()),
            visibility: ActiveValue::Set(dto.owner.visibility.clone()),
            negotiation_agent_process_id: ActiveValue::Set(
                dto.negotiation_agent_process_id.to_string(),
            ),
            id_key: ActiveValue::Set(dto.id_key),
            id_value: ActiveValue::Set(dto.id_value),
        }
    }
}

impl From<&NewNegotiationIdentifierModel> for ActiveModel {
    fn from(value: &NewNegotiationIdentifierModel) -> Self {
        value.clone().into()
    }
}

#[derive(Default)]
pub struct EditNegotiationIdentifierModel {
    pub id_key: Option<String>,
    pub id_value: Option<String>,
}
