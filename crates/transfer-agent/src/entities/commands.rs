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

use crate::entities::ids::{MessageId, ParticipantId, TransferProcessId};
use crate::entities::message_envelope::MessageEnvelope;
use crate::entities::protocol::{ProtocolId, ProtocolMessageType, ProtocolState, StateMetadata};
use crate::entities::transfer_message::Direction;
use dataplane_api::entities::TransferRole;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use url::Url;
use urn::Urn;
use ymir_core::types::access::Visibility;
use ymir_oauth::Owner;

/// CommandType for creating a new `TransferProcess`
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTransferProcessCommand {
    pub id: Option<TransferProcessId>,
    #[serde(default)]
    pub visibility: Option<Visibility>,
    #[serde(skip)]
    pub owner: Option<Owner>,
    pub role: TransferRole,
    pub protocol: ProtocolId,
    pub initial_state: ProtocolState,
    pub initial_state_metadata: StateMetadata,
    pub callback_address: Option<Url>,
    pub connector_instance_id: Option<String>,
    pub agreement_id: Urn,
    pub peer_participant_id: ParticipantId,
    pub identifiers: Option<HashMap<String, String>>,
    pub properties: Option<Value>,
}

/// CommandType for editing a new `TransferProcess`
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditTransferProcessCommand {
    pub state: Option<ProtocolState>,
    pub state_metadata: Option<StateMetadata>,
    pub identifiers: Option<HashMap<String, String>>,
    pub properties: Option<Value>,
    pub error_details: Option<Value>,
}

/// CommandType for creating a new `TransferMessage`
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewTransferMessageCommand {
    pub id: Option<MessageId>,
    pub transfer_process_id: TransferProcessId,
    #[serde(default)]
    pub visibility: Option<Visibility>,
    #[serde(skip)]
    pub owner: Option<Owner>,
    pub direction: Direction,
    pub protocol: ProtocolId,
    pub message_type: ProtocolMessageType,
    pub state_transition_from: ProtocolState,
    pub state_transition_to: ProtocolState,
    pub envelope: MessageEnvelope,
}
