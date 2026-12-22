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

use async_trait::async_trait;
use ymir_core::errors::Outcome;
use ymir_core::types::access::{RolePath, Visibility};
use ymir_core::utils::base_url;
use ymir_dataspace::entities::participant_relation::VERIFICATION_USER_ID;
use ymir_dataspace::entities::{participant, participant_relation};
use ymir_dataspace::ParticipantType;
use ymir_gnap::entities::{received_grant, sent_grant};

use crate::services::HasRepo;

/// Storing the participants this connector deals with and the users' relations with them.
#[async_trait]
pub trait ParticipantRecordModule: HasRepo + Send + Sync + 'static {
    /// Adds the participant if new (an existing one is left as it is) and `relation` with it.
    async fn record_participant(
        &self,
        plan: participant::Plan,
        relation: participant_relation::Model,
    ) -> Outcome<participant::Model> {
        let model = self.repo().participant().create_if_absent(plan).await?;
        self.repo()
            .participant_relation()
            .force_update(relation)
            .await?;
        Ok(model)
    }
}

/// The participant `grant` was sent to, as a `kind`.
pub fn participant_plan(grant: &sent_grant::Model, kind: ParticipantType) -> participant::Plan {
    participant::Plan {
        participant_id: grant.participant_id.clone(),
        participant_nick: grant.participant_nick.clone(),
        participant_type: kind,
        base_url: base_url(&grant.grant_endpoint),
        extra_fields: None,
    }
}

/// The relation of the user who sent `grant` with its participant.
pub fn grant_relation(grant: &sent_grant::Model) -> participant_relation::Model {
    participant_relation::Model {
        user_id: grant.user_id.clone(),
        username: grant.username.clone(),
        participant_id: grant.participant_id.clone(),
        role: grant.role.clone(),
        visibility: grant.visibility.clone(),
    }
}

/// The agent `holder` of the approved `grant`, reached at `callback`: its nick and what else its
/// client said of itself, from the grant.
pub fn holder_plan(
    holder: &str,
    grant: &received_grant::Model,
    callback: &str,
) -> participant::Plan {
    participant::Plan {
        participant_id: holder.to_string(),
        participant_nick: grant.participant_nick.clone(),
        participant_type: ParticipantType::Agent,
        base_url: base_url(callback),
        extra_fields: Some(grant.extra_fields.clone()),
    }
}

/// The anonymous relation of the verification user with `holder`, under `role`.
pub fn holder_relation(role: &RolePath, holder: &str) -> participant_relation::Model {
    participant_relation::Model {
        user_id: VERIFICATION_USER_ID.to_string(),
        username: None,
        participant_id: holder.to_string(),
        role: role.clone(),
        visibility: Visibility::Anonymous,
    }
}
