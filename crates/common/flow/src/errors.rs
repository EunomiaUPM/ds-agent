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

//! The conflict of ds-agent: what is asked clashes with what is stored (HTTP 409).

use std::fmt::{Display, Formatter};

use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// What is asked clashes with what is stored: a stale version, a race, something already there.
#[derive(Debug)]
pub struct ConflictError {
    pub reason: String,
}

impl Display for ConflictError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for ConflictError {}

impl DomainError for ConflictError {
    fn class(&self) -> ErrorClass {
        ErrorClass::Conflict
    }
    fn code(&self) -> u16 {
        4090
    }
    fn message(&self) -> &'static str {
        "Conflict Error"
    }
}

/// `Errors::conflict(...)` and `is_conflict()`, available with this trait in scope.
pub trait ConflictErrors {
    /// A [`ConflictError`].
    fn conflict(reason: impl Into<String>) -> Errors;
    /// Whether this is a conflict, this one or that of an agent.
    fn is_conflict(&self) -> bool;
}

impl ConflictErrors for Errors {
    fn conflict(reason: impl Into<String>) -> Errors {
        Errors::domain(ConflictError {
            reason: reason.into(),
        })
    }
    fn is_conflict(&self) -> bool {
        self.domain_error()
            .is_some_and(|error| error.class() == ErrorClass::Conflict)
    }
}
