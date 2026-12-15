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

//! The agent as a module and as a standalone binary.

mod admin_module;
mod boot;
mod composition;
pub mod context;
mod dataflows_module;
pub mod events;
mod points;
mod ports;

pub use boot::TransferBoot;
pub use composition::TransferAgentModule;
pub use events::TransferEvents;
pub use points::TransferPoints;
pub use ports::TransferPorts;
