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

//! Our policy decision point: evaluates compiled policies with four-valued logic, and the core
//! pieces (operators, `dateTime`, `sinceAgreement`, `use` and `read`).
//!
//! No agent depends on this crate except from its composition root.

pub mod engine;
pub mod pieces;
pub mod remote;
pub mod setup;

pub use engine::PolicyEngine;
pub use setup::EngineSettings;
