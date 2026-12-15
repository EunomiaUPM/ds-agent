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

//! The one map from a failed door to what the caller sees, per kind of entry point.

use axum::http::header::WWW_AUTHENTICATE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::json;
use ymir_core::errors::Errors;

/// The kind of entry point a door guards; it decides how much a failure reveals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// Management APIs (GUI, RPC), for local users.
    Management,
    /// DSP negotiation and transfer: a failure looks like a missing process (DSP 10.1.2.3).
    DspProcess,
    /// DSP catalog: every failure is a 401.
    DspCatalog,
    /// Dataplane data requests, with a transfer token.
    DataPlane,
    /// Public routes: well-known, public references, schemas.
    Public,
}

/// Why door 1 (identity) or door 2 (scope) turned a request away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DoorFailure {
    /// Door 1: no credential, or one nobody here issued.
    Identity(String),
    /// Door 2: a known caller that may not call this door.
    Scope(String),
    /// The resource the credential is for does not exist.
    Unknown(String),
    /// The door could not decide; it never lets the request through.
    Unavailable(String),
}

impl DoorFailure {
    /// Sorts an error of the token checks into its door.
    pub fn from_error(error: &Errors) -> Self {
        match error {
            Errors::UnauthorizedError { .. } => Self::Identity(error.to_string()),
            Errors::ForbiddenError { .. } => Self::Scope(error.to_string()),
            Errors::MissingResourceError { .. } => Self::Unknown(error.to_string()),
            _ => Self::Unavailable(error.to_string()),
        }
    }

    /// The table of chapter "Las cuatro puertas": door x entry -> status.
    pub fn status(&self, entry: EntryKind) -> StatusCode {
        use EntryKind as E;
        match (entry, self) {
            (E::DspProcess, _) => StatusCode::NOT_FOUND,
            (E::DspCatalog, _) => StatusCode::UNAUTHORIZED,
            (_, Self::Identity(_)) => StatusCode::UNAUTHORIZED,
            (_, Self::Scope(_)) => StatusCode::FORBIDDEN,
            (_, Self::Unknown(_)) => StatusCode::NOT_FOUND,
            (_, Self::Unavailable(_)) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Identity(m) | Self::Scope(m) | Self::Unknown(m) | Self::Unavailable(m) => m,
        }
    }

    /// The response at `entry`: DSP reveals nothing, management answers OAuth-style JSON.
    pub fn respond(&self, entry: EntryKind) -> Response {
        let status = self.status(entry);
        match entry {
            EntryKind::DspProcess | EntryKind::DspCatalog => status.into_response(),
            EntryKind::DataPlane | EntryKind::Public => {
                (status, self.message().to_string()).into_response()
            }
            EntryKind::Management => {
                let error = match status {
                    StatusCode::UNAUTHORIZED => "unauthorized",
                    StatusCode::FORBIDDEN => "forbidden",
                    StatusCode::NOT_FOUND => "not_found",
                    _ => "server_error",
                };
                let body = json!({ "error": error, "error_description": self.message() });
                let mut response = (status, axum::Json(body)).into_response();
                if status == StatusCode::UNAUTHORIZED {
                    response.headers_mut().insert(
                        WWW_AUTHENTICATE,
                        HeaderValue::from_static("Bearer error=\"invalid_token\""),
                    );
                }
                response
            }
        }
    }
}
