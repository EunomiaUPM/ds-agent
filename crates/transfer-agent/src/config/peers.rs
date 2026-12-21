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

/// The agents the transfer agent reaches when they run apart.
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct TransferPeers {
    pub auth: ApiAddress,
    /// The catalog agent, which hosts the connector instances too.
    pub catalog: ApiAddress,
    /// The negotiation agent, which holds the agreements.
    pub contracts: ApiAddress,
}

impl TransferPeers {
    /// Every agent at `address`, as in the monolith.
    pub fn all_at(address: &ApiAddress) -> Self {
        Self {
            auth: address.clone(),
            catalog: address.clone(),
            contracts: address.clone(),
        }
    }
}
