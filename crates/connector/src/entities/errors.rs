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

//! Domain conflict errors for connector template and instance lifecycle guards.

use std::fmt::{Display, Formatter};

use axum::http::StatusCode;
use ymir_core::errors::{DomainError, ErrorClass, Errors};

/// A change to a connector template or instance that clashes with what is stored (HTTP 409).
#[derive(Debug)]
pub enum ConnectorConflict {
    /// A template with that name and version already exists.
    TemplateExists { name: String, version: String },
    /// A template that connector instances still use.
    TemplateInUse { name: String, version: String },
    /// An instance that active transfers still use.
    InstanceInUse { id: String, active: u64 },
    /// The distribution already has a connector instance; `detail` is what the database said.
    DistributionTaken { detail: String },
}

impl Display for ConnectorConflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TemplateExists { name, version } => {
                write!(f, "connector template {name}:{version} already exists")
            }
            Self::TemplateInUse { name, version } => write!(
                f,
                "connector template {name}:{version} is still referenced by one or more connector instances"
            ),
            Self::InstanceInUse { id, active } => write!(
                f,
                "connector instance {id} is referenced by {active} active transfer(s); terminate them before deleting the instance"
            ),
            Self::DistributionTaken { detail } => f.write_str(detail),
        }
    }
}

impl std::error::Error for ConnectorConflict {}

impl DomainError for ConnectorConflict {
    fn class(&self) -> ErrorClass {
        ErrorClass::Conflict
    }
    fn code(&self) -> u16 {
        match self {
            Self::TemplateExists { .. } => 4950,
            Self::TemplateInUse { .. } => 4951,
            Self::InstanceInUse { .. } => 4952,
            Self::DistributionTaken { .. } => 4953,
        }
    }
    fn message(&self) -> &'static str {
        match self {
            Self::TemplateExists { .. } => "Connector template already exists",
            Self::TemplateInUse { .. } => "Connector template in use",
            Self::InstanceInUse { .. } => "Connector instance in use",
            Self::DistributionTaken { .. } => "Distribution already has a connector instance",
        }
    }
}

/// The connector's conflicts as `Errors::template_exists(...)` and the like, with this trait in scope.
pub trait ConnectorErrors {
    fn template_exists(name: impl Into<String>, version: impl Into<String>) -> Errors;
    fn template_in_use(name: impl Into<String>, version: impl Into<String>) -> Errors;
    fn instance_in_use(id: impl Into<String>, active: u64) -> Errors;
    fn distribution_taken(detail: impl Into<String>) -> Errors;
    /// Whether it maps to HTTP 409 Conflict.
    fn is_conflict(&self) -> bool;
}

impl ConnectorErrors for Errors {
    fn template_exists(name: impl Into<String>, version: impl Into<String>) -> Errors {
        Errors::domain(ConnectorConflict::TemplateExists {
            name: name.into(),
            version: version.into(),
        })
    }
    fn template_in_use(name: impl Into<String>, version: impl Into<String>) -> Errors {
        Errors::domain(ConnectorConflict::TemplateInUse {
            name: name.into(),
            version: version.into(),
        })
    }
    fn instance_in_use(id: impl Into<String>, active: u64) -> Errors {
        Errors::domain(ConnectorConflict::InstanceInUse {
            id: id.into(),
            active,
        })
    }
    fn distribution_taken(detail: impl Into<String>) -> Errors {
        Errors::domain(ConnectorConflict::DistributionTaken {
            detail: detail.into(),
        })
    }
    fn is_conflict(&self) -> bool {
        self.info().status_code == StatusCode::CONFLICT
    }
}
