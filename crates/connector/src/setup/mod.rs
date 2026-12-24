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

//! Builds the connector, as a module the catalog hosts. Read in this order: `ports`, `context`,
//! `composition`.

mod composition;
pub mod context;
mod ports;

pub use composition::ConnectorModule;
pub use ports::{
    ActiveTransferGuard, ConnectorPorts, LateBoundTransferGuard, MockActiveTransferGuard,
};
