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

//! The two families of policies: governance grants capabilities over a resource and never leaves
//! the provider; a contract (offer, agreement) rules the use of the data and travels in DSP.

use serde::{Deserialize, Serialize};

pub use common::facades::catalog::Capability;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PolicyFamily {
    Governance,
    Contract,
}

impl PolicyFamily {
    pub fn name(self) -> &'static str {
        match self {
            Self::Governance => "governance",
            Self::Contract => "contract",
        }
    }
}
