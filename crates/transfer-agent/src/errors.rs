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

//! The transfer agent's conflicts: a process changed meanwhile, or a data flow that cannot be
//! opened (409).

use std::fmt::{Display, Formatter};

use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// A change to a transfer process or data flow that clashes with what is stored.
#[derive(Debug)]
pub enum TransferConflict {
    /// Someone else moved the process meanwhile.
    VersionChanged,
    /// The flow `id` belongs to another control plane.
    ForeignFlow { id: String },
    /// The flow `id` is already open.
    FlowOpen { id: String },
}

impl Display for TransferConflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VersionChanged => f.write_str("Transfer Process version conflict"),
            Self::ForeignFlow { id } => write!(f, "{id} is not a flow of this control plane"),
            Self::FlowOpen { id } => write!(f, "data flow {id} is already open"),
        }
    }
}

impl std::error::Error for TransferConflict {}

impl DomainError for TransferConflict {
    fn class(&self) -> ErrorClass {
        ErrorClass::Conflict
    }
    fn code(&self) -> u16 {
        match self {
            Self::VersionChanged => 4965,
            Self::ForeignFlow { .. } => 4966,
            Self::FlowOpen { .. } => 4967,
        }
    }
    fn message(&self) -> &'static str {
        match self {
            Self::VersionChanged => "Transfer process changed meanwhile",
            Self::ForeignFlow { .. } => "Data flow of another control plane",
            Self::FlowOpen { .. } => "Data flow already open",
        }
    }
}

/// The transfer agent's conflicts as `Errors::transfer_changed()` and the like, with this trait in
/// scope.
pub trait TransferErrors {
    fn transfer_changed() -> Errors;
    fn foreign_flow(id: impl Into<String>) -> Errors;
    fn flow_open(id: impl Into<String>) -> Errors;
}

impl TransferErrors for Errors {
    fn transfer_changed() -> Errors {
        Errors::domain(TransferConflict::VersionChanged)
    }
    fn foreign_flow(id: impl Into<String>) -> Errors {
        Errors::domain(TransferConflict::ForeignFlow { id: id.into() })
    }
    fn flow_open(id: impl Into<String>) -> Errors {
        Errors::domain(TransferConflict::FlowOpen { id: id.into() })
    }
}
