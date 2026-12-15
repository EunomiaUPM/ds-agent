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

//! The `transfer.dataplane` entries the configuration declares.

use common::extensions::{DataPlaneConfig, DataPlaneModality, DeclTrait};
use dataplane_api::extensions::DataPlaneSpec;
use ymir_core::errors::Outcome;

use crate::dps::DpsTransport;
use crate::grpc::GrpcTransport;

/// Turns `extensions.dataplanes` into declarations for `DataPlanes::freeze_with`.
pub struct ConfiguredDataPlanes;

impl ConfiguredDataPlanes {
    /// Asks the gRPC ones what they serve; one that does not answer stops the boot.
    pub async fn declare(
        configured: &[DataPlaneConfig],
    ) -> Outcome<Vec<Box<dyn DeclTrait<DataPlaneSpec>>>> {
        let mut decls: Vec<Box<dyn DeclTrait<DataPlaneSpec>>> = Vec::new();
        for config in configured {
            decls.push(Box::new(match config.modality {
                DataPlaneModality::Dps => DpsTransport::declare(config),
                DataPlaneModality::Grpc => GrpcTransport::describe(config).await?,
            }));
        }
        Ok(decls)
    }
}
