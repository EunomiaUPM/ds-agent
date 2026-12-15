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

//! Signaling over gRPC, contract `eunomia.dataplane.v1`: the data plane is asked at boot what it
//! serves, and calls back our `DataFlowCallbacks`.

mod mappers;
mod transport;

/// The generated `eunomia.dataplane.v1` contract.
pub mod proto {
    tonic::include_proto!("eunomia.dataplane.v1");
}

pub use transport::GrpcTransport;
