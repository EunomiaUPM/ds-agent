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

use serde::{Deserialize, Serialize};
use ymir_core::config::address::ApiAddress;

/// The address of every agent the gateway forwards to.
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct GatewayUpstreams {
    pub auth: ApiAddress,
    pub catalog: ApiAddress,
    /// The negotiation agent.
    pub contracts: ApiAddress,
    pub transfer: ApiAddress,
}

impl GatewayUpstreams {
    /// Every agent at `address`, as in the monolith.
    pub fn all_at(address: &ApiAddress) -> Self {
        Self {
            auth: address.clone(),
            catalog: address.clone(),
            contracts: address.clone(),
            transfer: address.clone(),
        }
    }
}
