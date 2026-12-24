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

//! Builds every agent in one process, as a module and as a binary. Read in this order: `boot`,
//! `composition`, `shared`, `extensions`, `own_auth`, `agents`.

mod agents;
mod boot;
mod composition;
mod extensions;
mod own_auth;
mod shared;

pub use boot::AgentBoot;
pub use composition::AgentModule;
