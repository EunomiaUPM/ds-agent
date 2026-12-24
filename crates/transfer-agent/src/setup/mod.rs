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

//! Builds the agent, as a module and as a binary. Read in this order: `boot`, `extensions`,
//! `ports`, `dataplane_links`, `context`, `composition`. Each `*_module` is a door into the
//! agent; peers come through the one in `protocols::dsp`.

mod admin_module;
mod boot;
mod composition;
pub mod context;
mod dataflows_module;
mod dataplane_links;
mod extensions;
mod ports;

pub use boot::AgentBoot;
pub use composition::AgentModule;
pub use extensions::{AgentExtensions, DataplanePoints};
pub use ports::AgentPorts;
