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

/// The agents the catalog reaches when they run apart.
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct CatalogPeers {
    pub auth: ApiAddress,
    /// The negotiation agent, whose DSP base the catalog announces.
    pub contracts: ApiAddress,
    /// The transfer agent, asked whether a connector instance is in use before deleting it;
    /// without it, instances are deleted without asking.
    #[serde(default)]
    pub transfer: Option<ApiAddress>,
}

impl CatalogPeers {
    /// Every agent at `address`, as in the monolith.
    pub fn all_at(address: &ApiAddress) -> Self {
        Self {
            auth: address.clone(),
            contracts: address.clone(),
            transfer: Some(address.clone()),
        }
    }
}
