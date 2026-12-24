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

//! Builds the agent, as a module and as a binary. Read in this order: `boot`, `ports`, `context`,
//! `composition`, `seeders`. `admin_module` is the door of its users; peers and public readers
//! come through `protocols::dsp` and `profiles`.

pub mod admin_module;
mod boot;
mod composition;
pub mod context;
mod ports;
mod seeders;

pub use boot::AgentBoot;
pub use composition::AgentModule;
pub use ports::AgentPorts;
pub use seeders::{MainCatalogProvisioner, PolicyTemplateLoader, RegistrySync};
