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

use ymir_core::config::address::ApiAddress;
use ymir_module_loader::config::ConnectionConfig;

use super::{GatewayConfig, GatewayUpstreams};

/// What the gateway runs with, taken from the agent's config: its own address, whether it runs
/// in production and its section.
#[derive(Clone, Debug)]
pub struct GatewaySettings {
    address: ApiAddress,
    /// In production, CORS only admits the gateway's own origin.
    is_prod: bool,
    upstreams: GatewayUpstreams,
    discovery_allow_private_egress: bool,
}

impl GatewaySettings {
    /// Without upstreams in `gateway`, every agent is at `address`.
    pub fn new(
        address: &ApiAddress,
        connection: &ConnectionConfig,
        gateway: &GatewayConfig,
    ) -> Self {
        let upstreams = gateway
            .upstreams()
            .cloned()
            .unwrap_or_else(|| GatewayUpstreams::all_at(address));
        Self {
            address: address.clone(),
            is_prod: connection.is_prod,
            upstreams,
            discovery_allow_private_egress: gateway.discovery_allow_private_egress(),
        }
    }
    pub fn address(&self) -> &ApiAddress {
        &self.address
    }
    pub fn is_prod(&self) -> bool {
        self.is_prod
    }
    pub fn upstreams(&self) -> &GatewayUpstreams {
        &self.upstreams
    }
    pub fn discovery_allow_private_egress(&self) -> bool {
        self.discovery_allow_private_egress
    }
}
