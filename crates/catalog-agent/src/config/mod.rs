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

//! The `catalog` section, what the catalog runs with, and the config of the agent run on its own.

mod agent;
mod datahub;
mod federation;
mod governance;
mod peers;
mod section;
mod settings;

pub use agent::CatalogAgentConfig;
pub use datahub::DatahubConfig;
pub use federation::FederationConfig;
pub use governance::{GovernanceConfig, GovernanceDefault};
pub use peers::CatalogPeers;
pub use section::CatalogConfig;
pub use settings::CatalogSettings;
