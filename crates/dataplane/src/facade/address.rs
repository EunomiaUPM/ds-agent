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

//! The hooks' data address and the engine's `DataplaneAddress`: credentials travel as the
//! `authType` and `authorization` endpoint properties.

use dataplane_spi::entities::{DataAddressDto, EndpointPropertyDto};

use crate::DataplaneAddress;

impl From<DataAddressDto> for DataplaneAddress {
    fn from(dto: DataAddressDto) -> Self {
        Self::from(&dto)
    }
}

impl From<&DataAddressDto> for DataplaneAddress {
    fn from(dto: &DataAddressDto) -> Self {
        DataplaneAddress {
            endpoint_type: dto.endpoint_type.clone(),
            endpoint: dto.endpoint.clone().unwrap_or_default(),
            authorization_type: dto
                .endpoint_properties
                .as_deref()
                .and_then(|ps| ps.iter().find(|p| p.name == "authType"))
                .map(|p| p.value.clone()),
            authorization: dto
                .endpoint_properties
                .as_deref()
                .and_then(|ps| ps.iter().find(|p| p.name == "authorization"))
                .map(|p| p.value.clone()),
        }
    }
}

impl From<DataplaneAddress> for DataAddressDto {
    fn from(addr: DataplaneAddress) -> Self {
        let mut props: Vec<EndpointPropertyDto> = Vec::new();
        if let Some(auth_type) = addr.authorization_type {
            props.push(EndpointPropertyDto {
                name: "authType".to_string(),
                value: auth_type,
            });
        }
        if let Some(authorization) = addr.authorization {
            props.push(EndpointPropertyDto {
                name: "authorization".to_string(),
                value: authorization,
            });
        }
        DataAddressDto {
            endpoint_type: addr.endpoint_type,
            endpoint: Some(addr.endpoint),
            endpoint_properties: if props.is_empty() { None } else { Some(props) },
        }
    }
}
