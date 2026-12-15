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

//! What the control plane and a remote data plane tell each other; the JSON form is DPS's.

use std::fmt::{Display, Formatter};
use std::str::FromStr;

use dataplane_api::entities::{DataAddressDto, DataplaneSignal};
use serde::{Deserialize, Serialize};
use urn::Urn;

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

/// The calls that open a flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowOpening {
    Prepare,
    Start,
}

impl Display for FlowOpening {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Prepare => "prepare",
            Self::Start => "start",
        })
    }
}

/// The calls that move an open flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowMove {
    Started,
    Suspend,
    Resume,
    Completed,
    Terminate,
}

impl Display for FlowMove {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Started => "started",
            Self::Suspend => "suspend",
            Self::Resume => "resume",
            Self::Completed => "completed",
            Self::Terminate => "terminate",
        })
    }
}

/// What the data plane calls us back for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowNotice {
    Prepared,
    Started,
    Completed,
    Errored,
}

impl FromStr for FlowNotice {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "prepared" => Ok(Self::Prepared),
            "started" => Ok(Self::Started),
            "completed" => Ok(Self::Completed),
            "errored" => Ok(Self::Errored),
            _ => Err(()),
        }
    }
}

impl FlowNotice {
    /// The signal the control plane understands; an errored flow fails the transfer.
    pub fn signal(self, transfer_process_id: Urn, body: DataFlowTransition) -> DataplaneSignal {
        match self {
            Self::Prepared => DataplaneSignal::Prepared {
                transfer_process_id,
                address: body.data_address,
            },
            Self::Started => DataplaneSignal::Started {
                transfer_process_id,
                address: body.data_address,
            },
            Self::Completed => DataplaneSignal::Completed {
                transfer_process_id,
            },
            Self::Errored => DataplaneSignal::Failed {
                transfer_process_id,
                code: "DATAPLANE_ERRORED".into(),
                reason: body
                    .reason
                    .unwrap_or_else(|| "the data plane reported an error".into()),
            },
        }
    }
}
