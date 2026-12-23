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

//! The extension points, frozen once for every agent of the process.

use std::sync::Arc;

use common_extensions::ExtensionContext;
use dataplane_remote::configured::ConfiguredDataPlanes;
use policy_api::setup::FrozenExtensions;
use policy_engine::remote::grpc::GrpcExtensions;
use policy_engine::PolicyEngine;
use transfer_agent::setup::TransferPoints;
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;

use crate::DsAgentConfig;

pub(super) struct Extensions {
    pub frozen: FrozenExtensions,
    /// The points that only transfer has.
    pub transfer: TransferPoints,
}

impl Extensions {
    /// With our policy engine, and what the config declares outside the process.
    pub async fn freeze(config: &DsAgentConfig, root: &RootContext) -> Outcome<Self> {
        let sections = config.to_json()?;
        let extensions = config.extensions();
        let remote = GrpcExtensions::describe(&extensions.grpc).await?;
        let configured = ConfiguredDataPlanes::declare(&extensions.dataplanes).await?;
        let (frozen, transfer) = FrozenExtensions::freeze_remote(
            ExtensionContext::new(Arc::new(root.clone()), sections),
            extensions.clone(),
            remote,
            |tables| Arc::new(PolicyEngine::new(tables)),
            |freezer| TransferPoints::freeze(freezer, configured),
        )?;
        let frozen = frozen.with_max_duration(&config.agreements().max_duration)?;
        Ok(Self { frozen, transfer })
    }
}
