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

//! Why a Transfer Process reached its current state. Persisted alongside it and
//! used by the transition validator.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use ymir_core::errors::Errors;

/// Who caused the current state, such as `BY_PROVIDER`.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum TransferDSPStateAttribute {
    #[serde(rename = "ON_REQUEST")]
    OnRequest,
    #[serde(rename = "BY_PROVIDER")]
    ByProvider,
    #[serde(rename = "BY_CONSUMER")]
    ByConsumer,
}

impl FromStr for TransferDSPStateAttribute {
    type Err = Errors;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "ON_REQUEST" => Ok(Self::OnRequest),
            "BY_PROVIDER" => Ok(Self::ByProvider),
            "BY_CONSUMER" => Ok(Self::ByConsumer),
            _ => Err(Errors::parse("State Attribute not recognized", None)),
        }
    }
}

impl fmt::Display for TransferDSPStateAttribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransferDSPStateAttribute::OnRequest => f.write_str("ON_REQUEST"),
            TransferDSPStateAttribute::ByProvider => f.write_str("BY_PROVIDER"),
            TransferDSPStateAttribute::ByConsumer => f.write_str("BY_CONSUMER"),
        }
    }
}
