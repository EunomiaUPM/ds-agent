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

//! The agreement agent's conflict: an agreement asked to move where its state does not allow (409).

use std::fmt::{Display, Formatter};

use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// A change an agreement's state no longer allows.
#[derive(Debug)]
pub enum AgreementConflict {
    /// No transition from `from` to `to`.
    InvalidTransition { from: String, to: String },
}

impl Display for AgreementConflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidTransition { from, to } => {
                write!(f, "Agreement cannot move from {from} to {to}")
            }
        }
    }
}

impl std::error::Error for AgreementConflict {}

impl DomainError for AgreementConflict {
    fn class(&self) -> ErrorClass {
        ErrorClass::Conflict
    }
    fn code(&self) -> u16 {
        match self {
            Self::InvalidTransition { .. } => 4960,
        }
    }
    fn message(&self) -> &'static str {
        match self {
            Self::InvalidTransition { .. } => "Agreement transition not allowed",
        }
    }
}

/// `Errors::invalid_transition(...)`, with this trait in scope.
pub trait AgreementErrors {
    fn invalid_transition(from: impl Into<String>, to: impl Into<String>) -> Errors;
}

impl AgreementErrors for Errors {
    fn invalid_transition(from: impl Into<String>, to: impl Into<String>) -> Errors {
        Errors::domain(AgreementConflict::InvalidTransition {
            from: from.into(),
            to: to.into(),
        })
    }
}
