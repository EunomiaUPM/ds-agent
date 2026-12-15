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

//! URNs and stored rows of the stub tenant. Auth doubles come from `common::test_utils::grpc`.

use agreement_agent::data::sea_orm::orm::agreement;
use chrono::Utc;
use common::facades::agreement::AgreementState;
use common::test_utils::grpc::TENANT;
use negotiation_agent::data::sea_orm::orm::{
    negotiation_message, negotiation_process, negotiation_process_identifier, offer,
};
use serde_json::json;

pub fn urn(n: u32) -> String {
    format!("urn:uuid:00000000-0000-0000-0000-{n:012}")
}

pub fn message_row(n: u32) -> negotiation_message::Model {
    negotiation_message::Model {
        id: urn(n),
        user_id: TENANT.to_string(),
        user_role: ymir_core::types::oauth::RolePath::root(),
        visibility: ymir_core::types::participants::Visibility::Private,
        negotiation_agent_process_id: urn(100),
        created_at: Utc::now().into(),
        direction: "inbound".into(),
        protocol: "dsp".into(),
        message_type: "ContractRequestMessage".into(),
        state_transition_from: "".into(),
        state_transition_to: "REQUESTED".into(),
        payload: json!({"@type": "ContractRequestMessage"}),
    }
}

pub fn offer_row(n: u32) -> offer::Model {
    offer::Model {
        id: urn(n),
        user_id: TENANT.to_string(),
        user_role: ymir_core::types::oauth::RolePath::root(),
        visibility: ymir_core::types::participants::Visibility::Private,
        negotiation_agent_process_id: urn(100),
        negotiation_agent_message_id: urn(200),
        offer_id: format!("offer-{n}"),
        offer_content: json!({"permission": []}),
        created_at: Utc::now().into(),
    }
}

pub fn agreement_row(n: u32) -> agreement::Model {
    agreement::Model {
        id: urn(n),
        user_id: TENANT.to_string(),
        user_role: ymir_core::types::oauth::RolePath::root(),
        visibility: ymir_core::types::participants::Visibility::Private,
        negotiation_agent_process_id: urn(100),
        negotiation_agent_message_id: urn(200),
        consumer_participant_id: "consumer".into(),
        provider_participant_id: "provider".into(),
        agreement_content: json!({"target": "urn:x"}),
        content_digest: None,
        target: urn(300),
        state: AgreementState::Active,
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

pub fn process_row(n: u32, role: &str, state: &str) -> negotiation_process::Model {
    negotiation_process::Model {
        id: urn(n),
        user_id: TENANT.to_string(),
        user_role: ymir_core::types::oauth::RolePath::root(),
        visibility: ymir_core::types::participants::Visibility::Private,
        state: state.into(),
        state_attribute: None,
        associated_agent_peer: "did:web:peer".into(),
        protocol: "DSP".into(),
        callback_address: Some("http://peer/dsp/current".into()),
        role: role.into(),
        properties: json!({}),
        error_details: None,
        version: 0,
        created_at: Utc::now().into(),
        updated_at: None,
    }
}

pub fn identifier_row(
    process: u32,
    key: &str,
    value: &str,
) -> negotiation_process_identifier::Model {
    negotiation_process_identifier::Model {
        id: format!("{}-{key}", urn(process)),
        user_id: TENANT.to_string(),
        user_role: ymir_core::types::oauth::RolePath::root(),
        visibility: ymir_core::types::participants::Visibility::Private,
        negotiation_agent_process_id: urn(process),
        id_key: key.into(),
        id_value: Some(value.into()),
    }
}
