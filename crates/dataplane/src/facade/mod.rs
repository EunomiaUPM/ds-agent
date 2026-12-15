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

//! The native data plane behind `transfer.dataplane`: one strategy per side and direction, and
//! the conversions between the hooks' data address and the engine's.

mod address;
mod consumer_pull;
mod consumer_push;
mod local;
mod provider_pull;
mod provider_push;
mod strategy;

pub use local::DataPlaneLocalFacade;
