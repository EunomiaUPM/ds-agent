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

//! Monolith: every agent in one process, sharing a root context and a single event bus.
//!
//! [`setup::MonolithModule`] builds the modules in dependency order so each facade resolves
//! in-process, and gathers their migrations in foreign-key order. [`setup::CoreBoot`] is the
//! boot behind the `monolith` binary and the published Docker image.

/// Service id used in logs and telemetry.
pub const SERVICE_NAME: &str = "agent";
/// Name shown in the boot banner.
pub const SERVICE_BIG_NAME: &str = "Agent";
pub mod setup;

mod config;
mod config_router;
mod landing;

pub use config::DsAgentConfig;
pub use config_router::ConfigRouter;
pub use landing::LandingRouter;
