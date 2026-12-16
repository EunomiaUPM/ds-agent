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

//! A policy phase: which action is decided at a checkpoint, what context it has, and whether a
//! pending constraint may pass.

use std::str::FromStr;

use serde::Serialize;

use crate::entities::context::ContextPart;
use crate::entities::family::Capability;
use crate::odrl::vocab::Vocab;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum PolicyPhase {
    CatalogDiscovery,
    ContractNegotiation,
    TransferStart,
    DataAccess,
    AgreementLifetime,
}

impl PolicyPhase {
    pub const ALL: [PolicyPhase; 5] = [
        Self::CatalogDiscovery,
        Self::ContractNegotiation,
        Self::TransferStart,
        Self::DataAccess,
        Self::AgreementLifetime,
    ];

    /// The capability governance must grant here; only discovery and negotiation are governed.
    pub fn capability(self) -> Option<Capability> {
        match self {
            Self::CatalogDiscovery => Some(Capability::Discover),
            Self::ContractNegotiation => Some(Capability::Negotiate),
            _ => None,
        }
    }

    /// What governance may read here: who asks and their credentials, never the offer.
    pub fn governance_provides(self) -> &'static [ContextPart] {
        use ContextPart::*;
        match self {
            Self::CatalogDiscovery => &[Clock, Peer, Credentials, Claims, Dataspace],
            Self::ContractNegotiation => &[Clock, Peer, Credentials, Claims, Dataspace],
            _ => &[],
        }
    }

    /// The contract action decided here, as a key of the action table.
    pub fn action(self) -> &'static str {
        match self {
            Self::CatalogDiscovery => Vocab::DISCOVER,
            Self::DataAccess => Vocab::READ,
            _ => Vocab::USE,
        }
    }

    pub fn allows_pending(self) -> bool {
        !matches!(self, Self::CatalogDiscovery | Self::DataAccess)
    }

    /// Decided ahead of the use, so time constraints are judged over the use's whole span.
    pub fn spans_time(self) -> bool {
        matches!(self, Self::ContractNegotiation)
    }

    /// The parts of the context every checkpoint of this phase provides.
    pub fn provides(self) -> &'static [ContextPart] {
        use ContextPart::*;
        match self {
            Self::CatalogDiscovery => &[Clock, Peer, Credentials, Claims, Dataspace],
            Self::ContractNegotiation => {
                &[Clock, Peer, Grant, Offer, Credentials, Claims, Dataspace]
            }
            Self::TransferStart => &[
                Clock,
                Peer,
                Grant,
                Agreement,
                Credentials,
                Claims,
                Dataspace,
            ],
            Self::DataAccess => &[Clock, Peer, Agreement, Request, Usage, Credentials, Claims],
            Self::AgreementLifetime => &[Clock, Peer, Agreement],
        }
    }
}

/// The name `checkpoint!(.., policy = TransferStart)` writes.
impl FromStr for PolicyPhase {
    type Err = String;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|p| format!("{p:?}") == name)
            .ok_or_else(|| format!("{name} is not a policy phase"))
    }
}
