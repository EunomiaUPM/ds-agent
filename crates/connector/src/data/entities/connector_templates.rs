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

use connector_api::ConnectorTemplateDto;
use sea_orm::entity::prelude::*;
use sea_orm::ActiveValue;
use serde::{Deserialize, Serialize};
use serde_json::json;
use urn::UrnBuilder;
use ymir_core::errors::Outcome;
use ymir_core::types::access::RolePath;
use ymir_core::types::access::Visibility;
use ymir_oauth::Owner;

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Deserialize, Serialize)]
#[sea_orm(table_name = "connector_templates")]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub name: String,
    #[sea_orm(primary_key, auto_increment = false)]
    pub version: String,
    pub user_id: String,
    pub user_role: RolePath,
    pub visibility: Visibility,
    pub author: String,
    pub created_at: DateTimeWithTimeZone,
    pub spec: serde_json::Value,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {
    #[sea_orm(has_many = "super::connector_instances::Entity")]
    ConnectorInstance,
}

impl Related<super::connector_instances::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::ConnectorInstance.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}

ymir_oauth::impl_owned!(Model);

#[derive(Clone)]
pub struct NewConnectorTemplateModel {
    pub owner: Owner,
    pub name: Option<String>,
    pub version: Option<String>,
    pub author: Option<String>,
    pub spec: serde_json::Value,
}

impl NewConnectorTemplateModel {
    /// Serializes the auth, interaction and parameter sections of `template` into a row of `owner`.
    pub fn of(template: ConnectorTemplateDto, owner: Owner) -> Outcome<Self> {
        let authentication = serde_json::to_value(template.authentication)?;
        let interaction = serde_json::to_value(template.interaction)?;
        let parameters = serde_json::to_value(template.parameters)?;
        let mut spec = json!({
            "authentication": authentication,
            "interaction": interaction,
            "parameters": parameters,
        });
        if let Some(desc) = template.metadata.description {
            spec["description"] = json!(desc);
        }
        Ok(Self {
            owner,
            name: template.metadata.name,
            version: template.metadata.version,
            author: template.metadata.author,
            spec,
        })
    }
}

impl From<NewConnectorTemplateModel> for ActiveModel {
    fn from(dto: NewConnectorTemplateModel) -> Self {
        let new_urn = UrnBuilder::new(
            "connector-template",
            uuid::Uuid::new_v4().to_string().as_str(),
        )
        .build()
        .expect("UrnBuilder failed");

        Self {
            name: ActiveValue::Set(dto.name.clone().unwrap_or(new_urn.to_string()).to_string()),
            version: ActiveValue::Set(dto.version.unwrap_or_else(|| "1.0".to_string())),
            user_id: ActiveValue::Set(dto.owner.user_id),
            user_role: ActiveValue::Set(dto.owner.role),
            visibility: ActiveValue::Set(dto.owner.visibility),
            author: ActiveValue::Set(dto.author.unwrap_or_else(|| "admin".to_string())),
            created_at: ActiveValue::Set(chrono::Utc::now().into()),
            spec: ActiveValue::Set(dto.spec),
        }
    }
}
