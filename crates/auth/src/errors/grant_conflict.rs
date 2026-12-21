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

use std::fmt::{Display, Formatter};

use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// Something asked of a grant or a verification that its state no longer allows.
#[derive(Debug)]
pub enum GrantConflict {
    /// A `PATCH` that needs more credentials and does not say how to present them.
    InteractRequired { grant_id: String },
    /// A presentation answered twice.
    AlreadyAnswered { state: String },
}

impl Display for GrantConflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InteractRequired { grant_id } => write!(
                f,
                "Grant {grant_id} needs more credentials; include interact to present them"
            ),
            Self::AlreadyAnswered { state } => {
                write!(f, "The presentation {state} was already answered")
            }
        }
    }
}

impl std::error::Error for GrantConflict {}

impl DomainError for GrantConflict {
    fn class(&self) -> ErrorClass {
        ErrorClass::Conflict
    }
    fn code(&self) -> u16 {
        match self {
            Self::InteractRequired { .. } => 4940,
            Self::AlreadyAnswered { .. } => 4980,
        }
    }
    fn message(&self) -> &'static str {
        match self {
            Self::InteractRequired { .. } => "Interaction required",
            Self::AlreadyAnswered { .. } => "Presentation already answered",
        }
    }
}

/// `Errors::interact_required(...)` and `Errors::already_answered(...)`, with this trait in scope.
pub trait GrantErrors {
    fn interact_required(grant_id: impl Into<String>) -> Errors;
    fn already_answered(state: impl Into<String>) -> Errors;
}

impl GrantErrors for Errors {
    fn interact_required(grant_id: impl Into<String>) -> Errors {
        Errors::domain(GrantConflict::InteractRequired {
            grant_id: grant_id.into(),
        })
    }
    fn already_answered(state: impl Into<String>) -> Errors {
        Errors::domain(GrantConflict::AlreadyAnswered {
            state: state.into(),
        })
    }
}
