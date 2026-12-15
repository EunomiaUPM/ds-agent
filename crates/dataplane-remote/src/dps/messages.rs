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

//! What the control plane and a DPS data plane send each other, in their JSON form.

use dataplane_api::entities::DataAddressDto;
use serde::{Deserialize, Serialize};

/// `prepare` and `start`: the flow is the transfer process, told whose and under what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataFlowMessage {
    pub message_id: String,
    pub data_flow_id: String,
    pub process_id: String,
    pub agreement_id: Option<String>,
    pub counter_party_id: Option<String>,
    pub profile: Option<String>,
    pub callback_address: Option<String>,
    pub data_address: Option<DataAddressDto>,
    #[serde(default)]
    pub labels: Vec<String>,
}

/// What `prepare` and `start` answer; an asynchronous one says `PREPARING` or `STARTING`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataFlowResponse {
    pub dataplane_id: Option<String>,
    pub data_address: Option<DataAddressDto>,
    pub state: Option<String>,
}

/// `started`, `suspend`, `resume`, `completed`, `terminate`, and the data plane's notices back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataFlowTransition {
    pub message_id: Option<String>,
    pub data_address: Option<DataAddressDto>,
    pub reason: Option<String>,
}
