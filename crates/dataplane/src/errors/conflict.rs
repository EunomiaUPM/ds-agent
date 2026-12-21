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

//! The dataplane's conflict: an API call on a process that only the manager may change (409).

use std::fmt::{Display, Formatter};

use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// A change to a dataplane process that the API does not allow.
#[derive(Debug)]
pub enum DataplaneConflict {
    /// Processes are created by the manager, never through the API.
    CreatedByManager,
    /// State and runtime configs belong to the manager.
    ManagedByManager,
    /// A process still running, in `state`.
    StillActive { state: String },
}

impl Display for DataplaneConflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CreatedByManager => {
                f.write_str("dataplane processes must be initialized through DataplaneManager")
            }
            Self::ManagedByManager => f.write_str(
                "dataplane lifecycle state and runtime configs are managed exclusively by DataplaneManager",
            ),
            Self::StillActive { state } => write!(
                f,
                "cannot delete active dataplane process in state {state}; terminate the transfer first"
            ),
        }
    }
}

impl std::error::Error for DataplaneConflict {}

impl DomainError for DataplaneConflict {
    fn class(&self) -> ErrorClass {
        ErrorClass::Conflict
    }
    fn code(&self) -> u16 {
        match self {
            Self::CreatedByManager => 4961,
            Self::ManagedByManager => 4962,
            Self::StillActive { .. } => 4963,
        }
    }
    fn message(&self) -> &'static str {
        match self {
            Self::CreatedByManager => "Dataplane process created by the manager",
            Self::ManagedByManager => "Dataplane process managed by the manager",
            Self::StillActive { .. } => "Dataplane process still active",
        }
    }
}

/// The dataplane's conflicts as `Errors::created_by_manager()` and the like, with this trait in scope.
pub trait DataplaneConflictErrors {
    fn created_by_manager() -> Errors;
    fn managed_by_manager() -> Errors;
    fn still_active(state: impl Into<String>) -> Errors;
}

impl DataplaneConflictErrors for Errors {
    fn created_by_manager() -> Errors {
        Errors::domain(DataplaneConflict::CreatedByManager)
    }
    fn managed_by_manager() -> Errors {
        Errors::domain(DataplaneConflict::ManagedByManager)
    }
    fn still_active(state: impl Into<String>) -> Errors {
        Errors::domain(DataplaneConflict::StillActive {
            state: state.into(),
        })
    }
}
