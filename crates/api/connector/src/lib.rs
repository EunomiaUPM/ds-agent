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

//! What others use of the connector: an instance, and the facade to read it, in its process or over
//! the catalog agent's API (feature `remote`). Templates and services are in `connector`.

mod facade;
#[cfg(feature = "remote")]
mod remote;
mod transfer_guard;
mod views;

pub use facade::{ConnectorInstanceFacadeTrait, MockConnectorInstanceFacadeTrait};
#[cfg(feature = "remote")]
pub use remote::{ActiveTransferRemoteGuard, ConnectorInstanceRemoteFacade};
pub use transfer_guard::{
    ActiveTransferGuard, ActiveTransfers, LateBoundTransferGuard, MockActiveTransferGuard,
};
pub use views::*;
