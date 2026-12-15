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

//! Between the signaling messages and their protobuf form.

use dataplane_api::entities::{DataAddressDto, EndpointPropertyDto};

use crate::grpc::proto::{DataAddress, DataFlow, DataFlowReply, EndpointProperty};
use crate::signaling::messages::{DataFlowMessage, DataFlowResponse};

impl From<DataAddressDto> for DataAddress {
    fn from(dto: DataAddressDto) -> Self {
        Self {
            endpoint_type: dto.endpoint_type,
            endpoint: dto.endpoint,
            endpoint_properties: dto
                .endpoint_properties
                .unwrap_or_default()
                .into_iter()
                .map(|p| EndpointProperty {
                    name: p.name,
                    value: p.value,
                })
                .collect(),
        }
    }
}

impl From<DataAddress> for DataAddressDto {
    fn from(address: DataAddress) -> Self {
        Self {
            endpoint_type: address.endpoint_type,
            endpoint: address.endpoint,
            endpoint_properties: Some(
                address
                    .endpoint_properties
                    .into_iter()
                    .map(|p| EndpointPropertyDto {
                        name: p.name,
                        value: p.value,
                    })
                    .collect(),
            ),
        }
    }
}

impl From<DataFlowMessage> for DataFlow {
    fn from(message: DataFlowMessage) -> Self {
        Self {
            message_id: message.message_id,
            data_flow_id: message.data_flow_id,
            agreement_id: message.agreement_id,
            counter_party_id: message.counter_party_id,
            profile: message.profile,
            callback_address: message.callback_address,
            data_address: message.data_address.map(DataAddress::from),
            labels: message.labels,
            role: message.role.map(|r| r.to_string()),
        }
    }
}

impl From<DataFlowReply> for DataFlowResponse {
    fn from(reply: DataFlowReply) -> Self {
        Self {
            dataplane_id: None,
            data_address: reply.data_address.map(DataAddressDto::from),
            state: Some(reply.state),
        }
    }
}
