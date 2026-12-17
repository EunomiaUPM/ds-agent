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

//! Repository errors for persisted compiled policy groups.

use thiserror::Error;
use ymir_core::errors::{Errors, RepoIntoErrors};

#[derive(Debug, Error)]
pub enum PolicyStoreRepoErrors {
    #[error("Compiled policy group '{0}' not found")]
    GroupNotFound(String),
    #[error("Error fetching compiled policy group: {0}")]
    FetchFailed(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error persisting compiled policy group: {0}")]
    WriteFailed(Box<dyn std::error::Error + Send + Sync>),
    #[error("Invalid persisted compiled policy data: {0}")]
    CorruptData(String),
}

impl RepoIntoErrors for PolicyStoreRepoErrors {
    fn into_errors(self) -> Errors {
        match self {
            Self::GroupNotFound(ref id) => Errors::missing_resource(id.clone(), self.to_string()),
            Self::CorruptData(msg) => Errors::parse(msg),
            other => Errors::db(other.to_string()).with_source(other),
        }
    }
}
