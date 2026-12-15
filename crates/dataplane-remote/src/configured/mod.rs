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

use crate::dps::DpsDataPlaneDecl;

/// Turns `extensions.dataplanes` into declarations for `DataPlanes::freeze_with`.
pub struct ConfiguredDataPlanes;

impl ConfiguredDataPlanes {
    pub fn decls(configured: &[DataPlaneConfig]) -> Vec<Box<dyn DeclTrait<DataPlaneSpec>>> {
        configured
            .iter()
            .filter_map(|plane| match plane.modality {
                DataPlaneModality::Dps => Some(Box::new(DpsDataPlaneDecl::new(plane.clone()))
                    as Box<dyn DeclTrait<DataPlaneSpec>>),
                DataPlaneModality::Grpc => {
                    tracing::warn!(dataplane = %plane.id, "gRPC data planes arrive with DP3");
                    None
                }
            })
            .collect()
    }
}
