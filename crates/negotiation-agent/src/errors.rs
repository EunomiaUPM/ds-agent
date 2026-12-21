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

//! The negotiation agent's conflict: a process changed since it was read (409).

use std::fmt::{Display, Formatter};

use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// A change to a negotiation process that clashes with what is stored.
#[derive(Debug)]
pub enum NegotiationConflict {
    /// Someone else moved the process meanwhile.
    VersionChanged,
}

impl Display for NegotiationConflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VersionChanged => f.write_str("Negotiation Process version conflict"),
        }
    }
}

impl std::error::Error for NegotiationConflict {}

impl DomainError for NegotiationConflict {
    fn class(&self) -> ErrorClass {
        ErrorClass::Conflict
    }
    fn code(&self) -> u16 {
        match self {
            Self::VersionChanged => 4964,
        }
    }
    fn message(&self) -> &'static str {
        match self {
            Self::VersionChanged => "Negotiation process changed meanwhile",
        }
    }
}

/// `Errors::negotiation_changed()`, with this trait in scope.
pub trait NegotiationErrors {
    fn negotiation_changed() -> Errors;
}

impl NegotiationErrors for Errors {
    fn negotiation_changed() -> Errors {
        Errors::domain(NegotiationConflict::VersionChanged)
    }
}
