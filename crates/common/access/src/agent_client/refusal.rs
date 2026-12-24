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

//! What another agent refuses, handed on as its local adapter would: same status, same code.

use std::fmt::{Display, Formatter};

use axum::http::StatusCode;
use ymir_core::errors::{DomainError, ErrorClass, ErrorInfo, Errors, PetitionFailure};

/// A request the agent asked understood and refused.
#[derive(Debug)]
pub struct AgentRefusal {
    class: ErrorClass,
    code: u16,
    reason: String,
}

impl AgentRefusal {
    /// The refusal behind a failed call; `None` when the call itself failed or the agent did not
    /// let the caller in.
    pub fn read(error: &Errors) -> Option<Self> {
        let Some(PetitionFailure::HttpStatus(status)) = error.failure() else {
            return None;
        };
        let class = match *status {
            StatusCode::BAD_REQUEST => ErrorClass::Invalid,
            StatusCode::CONFLICT => ErrorClass::Conflict,
            StatusCode::PRECONDITION_FAILED => ErrorClass::Precondition,
            StatusCode::UNPROCESSABLE_ENTITY => ErrorClass::Rejected,
            _ => return None,
        };
        let said: ErrorInfo = serde_json::from_str(error.reason()).ok()?;
        Some(Self {
            class,
            code: said.error_code,
            reason: said.details.unwrap_or(said.message),
        })
    }
}

impl Display for AgentRefusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for AgentRefusal {}

impl DomainError for AgentRefusal {
    fn class(&self) -> ErrorClass {
        self.class
    }
    fn code(&self) -> u16 {
        self.code
    }
    fn message(&self) -> &'static str {
        "Refused by another agent"
    }
}
