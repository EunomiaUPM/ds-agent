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

//! What the hooks talk about: the sides and direction of a transfer, its connector, the data
//! addresses, the profiles a data plane serves and the signals it sends back.

mod data_address;
mod profile;
mod signal;
mod transfer;

pub use data_address::{DataAddressDto, EndpointPropertyDto};
pub use profile::TransferProfile;
pub use signal::DataplaneSignal;
pub use transfer::{TransferContextConnectorRole, TransferDirection, TransferRole};
