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

//! ODRL as an RDF model: the admitted subset read from JSON-LD and written back without loss.
//!
//! `Set`, `Offer` and `Agreement`; `permission` and `prohibition`; `constraint`, `and` and `or`.
//! Anything else of ODRL is kept as a name in `unsupported`, and compiling rejects it.

/// Tests and generators only (decision A3); production policies arrive as JSON-LD.
#[cfg(feature = "builder")]
pub mod builder;
pub mod model;
pub mod read;
pub mod vocab;
pub mod write;

pub use model::{ConflictStrategy, OdrlConstraint, OdrlPolicy, OdrlRule, PolicyKind, RightOperand};
pub use read::OdrlReader;
pub use vocab::OdrlVocab;
pub use write::OdrlWriter;
