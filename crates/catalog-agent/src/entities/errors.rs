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

//! The failures of catalog writes that ymir has no constructor for: a conflict with what is
//! stored and a stale version.

use std::fmt::{Display, Formatter};

use axum::http::StatusCode;
use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// A catalog write that clashes with what is stored; `reason` says how.
#[derive(Debug)]
pub enum CatalogFailure {
    /// 409: a removed resource still linked, a second main, a version that exists already.
    Conflict { reason: String },
    /// 412: `If-Match` names a version that is no longer the stored one.
    Stale { reason: String },
}

impl Display for CatalogFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Conflict { reason } | Self::Stale { reason } => f.write_str(reason),
        }
    }
}

impl std::error::Error for CatalogFailure {}

impl DomainError for CatalogFailure {
    fn class(&self) -> ErrorClass {
        match self {
            Self::Conflict { .. } => ErrorClass::Conflict,
            Self::Stale { .. } => ErrorClass::Precondition,
        }
    }
    fn code(&self) -> u16 {
        match self {
            Self::Conflict { .. } => 4090,
            Self::Stale { .. } => 4120,
        }
    }
    fn message(&self) -> &'static str {
        match self {
            Self::Conflict { .. } => "Conflict with the stored catalog",
            Self::Stale { .. } => "The resource changed since it was read",
        }
    }
}

/// Constructors of the catalog's own failures.
pub struct CatalogErrors;

impl CatalogErrors {
    /// 409: the write contradicts what is stored (a removed resource still linked, a second main).
    pub fn conflict(reason: impl Into<String>) -> Errors {
        Errors::domain(CatalogFailure::Conflict {
            reason: reason.into(),
        })
    }

    /// Whether `err` is a 409 (e.g. a version that exists already).
    pub fn is_conflict(err: &Errors) -> bool {
        err.info().status_code == StatusCode::CONFLICT
    }

    /// 412: `If-Match` names a version that is no longer the stored one.
    pub fn stale(reason: impl Into<String>) -> Errors {
        Errors::domain(CatalogFailure::Stale {
            reason: reason.into(),
        })
    }
}
