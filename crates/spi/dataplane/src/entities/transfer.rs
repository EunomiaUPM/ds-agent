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

//! The sides and direction of a transfer, and the connector the provider serves it with.

use std::fmt::{Display, Formatter};
use std::str::FromStr;

use connector_api::ConnectorInstanceDto;
use serde::{Deserialize, Serialize};

/// Who moves the data: the provider pushes or the consumer pulls.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferDirection {
    Push,
    Pull,
}

/// Side this agent plays in a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferRole {
    #[serde(alias = "Provider")]
    Provider,
    #[serde(alias = "Consumer")]
    Consumer,
    #[serde(alias = "Relay")]
    Relay,
}

impl Display for TransferRole {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            TransferRole::Provider => f.write_str("provider"),
            TransferRole::Consumer => f.write_str("consumer"),
            TransferRole::Relay => f.write_str("relay"),
        }
    }
}

impl FromStr for TransferRole {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "provider" => Ok(TransferRole::Provider),
            "consumer" => Ok(TransferRole::Consumer),
            "relay" => Ok(TransferRole::Relay),
            other => Err(format!("unknown role: {other}")),
        }
    }
}

/// The connector backing this transfer: a provider resolves one from the
/// agreement; a consumer has none.
#[derive(Debug, Clone)]
pub enum TransferContextConnectorRole {
    ConsumerNotHavingConnector,
    ProviderHavingConnector(Box<ConnectorInstanceDto>),
}
