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

//! Agreements table.

use chrono::{DateTime, Utc};
use common_access::facades::agreement::AgreementState;
use sea_orm::prelude::{DateTimeWithTimeZone, Json};
use sea_orm::{
    ActiveModelBehavior, ActiveValue, DeriveEntityModel, DerivePrimaryKey, DeriveRelation,
    EnumIter, PrimaryKeyTrait,
};
use serde::{Deserialize, Serialize};
use urn::{Urn, UrnBuilder};
use ymir_core::types::access::RolePath;
use ymir_core::types::access::Visibility;
use ymir_oauth::Owner;

/// `agreement_agent_agreements` row: the ODRL agreement a negotiation reached, and its lifecycle.
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "agreement_agent_agreements")]
#[serde(rename_all = "camelCase")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub id: String,
    pub user_id: String,
    pub user_role: RolePath,
    pub visibility: Visibility,
    pub negotiation_agent_process_id: String,
    pub negotiation_agent_message_id: String,
    pub consumer_participant_id: String,
    pub provider_participant_id: String,
    pub agreement_content: Json,
    /// SHA-256 of the URDNA2015 form of the content.
    pub content_digest: Option<String>,
    pub target: String,
    pub state: AgreementState,
    /// Served unauthenticated at `/open` while ACTIVE; set explicitly, never from the grant.
    pub published: bool,
    pub signed_at: Option<DateTimeWithTimeZone>,
    pub valid_until: Option<DateTimeWithTimeZone>,
    pub ended_at: Option<DateTimeWithTimeZone>,
    pub end_reason: Option<String>,
    /// Vocabulary version it was signed under; set once the Hub exists (B6).
    pub vocabulary_version: Option<String>,
    /// Optimistic lock and cache key.
    pub version: i32,
    pub created_at: DateTimeWithTimeZone,
    pub updated_at: Option<DateTimeWithTimeZone>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}

impl ActiveModelBehavior for ActiveModel {}

ymir_oauth::impl_owned!(Model);

#[derive(Clone)]
pub struct NewAgreementModel {
    pub id: Option<Urn>,
    pub owner: Owner,
    pub negotiation_agent_process_id: Urn,
    pub negotiation_agent_message_id: Urn,
    pub consumer_participant_id: String,
    pub provider_participant_id: String,
    pub agreement_content: Json,
    pub content_digest: Option<String>,
    pub target: Urn,
}

impl From<NewAgreementModel> for ActiveModel {
    fn from(value: NewAgreementModel) -> Self {
        let new_urn = UrnBuilder::new(
            "negotiation-agreement",
            uuid::Uuid::new_v4().to_string().as_str(),
        )
        .build()
        .expect("UrnBuilder failed");
        Self {
            id: ActiveValue::Set(value.id.unwrap_or(new_urn).to_string()),
            user_id: ActiveValue::Set(value.owner.user_id.clone()),
            user_role: ActiveValue::Set(value.owner.role.clone()),
            visibility: ActiveValue::Set(value.owner.visibility.clone()),
            negotiation_agent_process_id: ActiveValue::Set(
                value.negotiation_agent_process_id.to_string(),
            ),
            negotiation_agent_message_id: ActiveValue::Set(
                value.negotiation_agent_message_id.to_string(),
            ),
            consumer_participant_id: ActiveValue::Set(value.consumer_participant_id),
            provider_participant_id: ActiveValue::Set(value.provider_participant_id),
            agreement_content: ActiveValue::Set(value.agreement_content),
            content_digest: ActiveValue::Set(value.content_digest),
            target: ActiveValue::Set(value.target.to_string()),
            state: ActiveValue::Set(AgreementState::Requested),
            published: ActiveValue::Set(false),
            signed_at: ActiveValue::Set(None),
            valid_until: ActiveValue::Set(None),
            ended_at: ActiveValue::Set(None),
            end_reason: ActiveValue::Set(None),
            vocabulary_version: ActiveValue::Set(None),
            version: ActiveValue::Set(1),
            created_at: ActiveValue::Set(Utc::now().into()),
            updated_at: ActiveValue::Set(None),
        }
    }
}

impl From<&NewAgreementModel> for ActiveModel {
    fn from(value: &NewAgreementModel) -> Self {
        value.clone().into()
    }
}

/// A move of the lifecycle; the repository applies it only from the state it expects.
#[derive(Clone, Debug, PartialEq)]
pub enum AgreementTransition {
    /// REQUESTED to ACTIVE, with the window and the vocabulary fixed at signing.
    Activate {
        signed_at: DateTime<Utc>,
        valid_until: DateTime<Utc>,
        vocabulary_version: Option<String>,
    },
    /// ACTIVE to a final state.
    End {
        state: AgreementState,
        reason: String,
        at: DateTime<Utc>,
    },
}

impl AgreementTransition {
    pub fn target(&self) -> AgreementState {
        match self {
            Self::Activate { .. } => AgreementState::Active,
            Self::End { state, .. } => *state,
        }
    }
}
