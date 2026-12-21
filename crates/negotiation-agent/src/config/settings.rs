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

use policy_api::AgreementLimits;
use ymir_core::config::address::ApiAddress;

/// What the negotiation agent runs with: its own address and the agreement limits.
#[derive(Clone, Debug)]
pub struct NegotiationSettings {
    address: ApiAddress,
    agreements: AgreementLimits,
}

impl NegotiationSettings {
    pub fn new(address: &ApiAddress, agreements: &AgreementLimits) -> Self {
        Self {
            address: address.clone(),
            agreements: agreements.clone(),
        }
    }
    pub fn address(&self) -> &ApiAddress {
        &self.address
    }
    pub fn agreements(&self) -> &AgreementLimits {
        &self.agreements
    }
}
