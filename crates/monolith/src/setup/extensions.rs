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

use policy_engine::EngineSettings;
use transfer_agent::setup::AgentExtensions;
use ymir_core::errors::Outcome;
use ymir_module_loader::RootContext;

use crate::DsAgentConfig;

pub(super) struct Extensions;

impl Extensions {
    /// The ones of transfer, whose decision point and policies every agent shares.
    pub async fn resolve(config: &DsAgentConfig, root: &RootContext) -> Outcome<AgentExtensions> {
        let engine = EngineSettings::new(config, config.extensions())?;
        let AgentExtensions { frozen, points } = AgentExtensions::resolve(&engine, root).await?;
        let frozen = frozen.with_max_duration(&config.agreements().max_duration)?;
        Ok(AgentExtensions { frozen, points })
    }
}
