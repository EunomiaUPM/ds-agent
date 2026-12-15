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

//! The extension points transfer freezes besides the policy ones, in the same catalogue.

use std::sync::Arc;

use common::extensions::{DeclTrait, Freezer};
use dataplane::engine::bindings::Bindings;
use dataplane_api::extensions::{DataPlaneSpec, DataPlanes};

/// `transfer.dataplane` and `dataplane.binding`, frozen.
pub struct TransferPoints {
    pub dataplanes: DataPlanes,
    pub bindings: Arc<Bindings>,
    /// Whether another control plane may drive the native data plane.
    pub serve_dataflows: bool,
}

impl TransferPoints {
    /// `configured` are the data planes outside the process.
    pub fn freeze(
        freezer: &mut Freezer,
        configured: Vec<Box<dyn DeclTrait<DataPlaneSpec>>>,
    ) -> Self {
        Self {
            dataplanes: DataPlanes::freeze_with(freezer, configured),
            bindings: Arc::new(Bindings::freeze(freezer)),
            serve_dataflows: freezer.config().serve_dataflows,
        }
    }
}
