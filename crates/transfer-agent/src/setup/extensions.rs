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

//! Which extensions are active: the ones every agent shares, and the ones only transfer has.

use std::sync::Arc;

use common_extensions::{DeclTrait, Freezer};
use dataplane::engine::bindings::Bindings;
use dataplane_remote::setup::ConfiguredDataPlanes;
use dataplane_spi::extensions::{DataPlaneSpec, DataPlanes};
use policy_engine::{EngineSettings, PolicyEngine};
use policy_spi::setup::FrozenExtensions;
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;

pub struct AgentExtensions {
    /// Checkpoints, policies and decision point, the same in every agent of the process.
    pub frozen: FrozenExtensions,
    pub points: DataplanePoints,
}

impl AgentExtensions {
    /// Freezes them once, with our engine as the decision point.
    pub async fn resolve(settings: &EngineSettings, root: &RootContext) -> Outcome<Self> {
        let configured = ConfiguredDataPlanes::compose(&settings.extensions().dataplanes).await?;
        let (frozen, points) = PolicyEngine::compose_with(settings, root, |freezer| {
            DataplanePoints::freeze(freezer, configured)
        })
        .await?;
        Ok(Self { frozen, points })
    }
}

/// `transfer.dataplane` and `dataplane.binding`, frozen in the same catalogue.
pub struct DataplanePoints {
    pub dataplanes: DataPlanes,
    pub bindings: Arc<Bindings>,
    /// Whether another control plane may drive the native data plane.
    pub serve_dataflows: bool,
}

impl DataplanePoints {
    /// `configured` are the data planes outside the process.
    fn freeze(freezer: &mut Freezer, configured: Vec<Box<dyn DeclTrait<DataPlaneSpec>>>) -> Self {
        Self {
            dataplanes: DataPlanes::freeze_with(freezer, configured),
            bindings: Arc::new(Bindings::freeze(freezer)),
            serve_dataflows: freezer.config().serve_dataflows,
        }
    }
}
