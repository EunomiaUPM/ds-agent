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

//! Stored agreement rows.

use agreement_agent::data::sea_orm::orm::agreement::Model;
use chrono::Utc;
use common_access::facades::agreement::AgreementState;
use serde_json::{Value, json};
use ymir_core::types::access::RolePath;
use ymir_core::types::access::Visibility;

pub const TENANT: &str = "tenant-1";

pub fn urn(n: u32) -> String {
    format!("urn:uuid:44444444-4444-4444-4444-{n:012}")
}

/// A row of `TENANT` in `state`.
pub fn row(id: &str, state: AgreementState) -> Model {
    Model {
        id: id.to_string(),
        user_id: TENANT.to_string(),
        user_role: RolePath::root(),
        visibility: Visibility::Private,
        negotiation_agent_process_id: "urn:uuid:process-1".to_string(),
        negotiation_agent_message_id: "urn:uuid:message-1".to_string(),
        consumer_participant_id: "did:web:consumer".to_string(),
        provider_participant_id: "did:web:provider".to_string(),
        agreement_content: json!({}),
        content_digest: None,
        target: "urn:dataset:1".to_string(),
        state,
        published: false,
        signed_at: None,
        valid_until: None,
        ended_at: None,
        end_reason: None,
        vocabulary_version: None,
        version: 1,
        created_at: Utc::now().into(),
        updated_at: None,
    }
}

/// The same row with `content`.
pub fn with_content(mut model: Model, content: Value) -> Model {
    model.agreement_content = content;
    model
}
