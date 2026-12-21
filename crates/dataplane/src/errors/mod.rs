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

mod conflict;

pub use conflict::{DataplaneConflict, DataplaneConflictErrors};

use axum::http::StatusCode;
use thiserror::Error;
use ymir_core::errors::{BadFormat, Errors, PetitionFailure};

#[derive(Debug, Error)]
pub enum DataplaneError {
    #[error("Dataplane Error: Transfer not found: {transfer_process_id}")]
    TransferNotFound { transfer_process_id: String },

    #[error("Dataplane Error: Command '{command}' is not valid in the current context")]
    UnexpectedCommand { command: String },

    #[error("Dataplane Error: Connector instance is not available")]
    ConnectorNotAvailable,

    #[error("Dataplane Error: No driver available for role={role}, interaction_mode={mode}")]
    NoDriverForCombination { role: String, mode: String },

    #[error("Dataplane Error: Auth config type mismatch: driver expected {expected}")]
    AuthConfigMismatch { expected: String },

    #[error("Dataplane Error: Feature not implemented: {feature}")]
    FeatureNotImplemented { feature: String },

    #[error("Dataplane Error: Wrong interaction type: expected {expected}, found {found}")]
    WrongInteractionType { expected: String, found: String },

    #[error("Dataplane Error: Unsupported protocol: {protocol}")]
    UnsupportedProtocol { protocol: String },

    #[error("Dataplane Error: Required transfer context is missing: {detail}")]
    MissingTransferContext { detail: String },

    #[error("Dataplane Error: Auth network error calling {url}: {reason}")]
    AuthNetworkError { url: String, reason: String },

    #[error("Dataplane Error: Auth endpoint {url} returned HTTP {status}: {body}")]
    AuthEndpointError {
        url: String,
        status: u16,
        body: String,
    },

    #[error("Dataplane Error: Failed to parse auth endpoint response from {url}: {reason}")]
    AuthResponseParseFailed { url: String, reason: String },

    #[error("Dataplane Error: Invalid HTTP header '{header}': {reason}")]
    InvalidHeaderValue { header: String, reason: String },

    #[error("Dataplane Error: Proxy HTTP request {method} {url} failed: {reason}")]
    ProxyRequestFailed {
        method: String,
        url: String,
        reason: String,
    },

    #[error("Dataplane Error: No connector available for pubsub operation '{operation}'")]
    PubSubConnectorNotAvailable { operation: String },

    #[error("Dataplane Error: PubSub {method} to {url} failed: {reason}")]
    PubSubRequestFailed {
        method: String,
        url: String,
        reason: String,
    },

    #[error("Dataplane Error: Failed to serialize runtime state: {reason}")]
    RuntimeSerializationFailed { reason: String },

    #[error("Dataplane Error: RoleConfig::NotDefined is not valid in dataplane context")]
    InvalidRoleConfig,

    #[error(
        "Dataplane Error: Unresolved runtime placeholder '{placeholder}' in {operation}.{field}"
    )]
    UnresolvedRuntimePlaceholder {
        operation: String,
        field: String,
        placeholder: String,
    },

    #[error("Dataplane Error: Invalid bodyTemplate for '{operation}': {reason}")]
    InvalidBodyTemplate { operation: String, reason: String },

    #[error("Dataplane Error: Invalid request URL for '{operation}' ({url}): {reason}")]
    InvalidRequestUrl {
        operation: String,
        url: String,
        reason: String,
    },
}

const DP: &str = "[Dataplane]";

impl From<DataplaneError> for Errors {
    fn from(e: DataplaneError) -> Errors {
        match e {
            DataplaneError::TransferNotFound {
                transfer_process_id,
            } => Errors::missing_resource(
                transfer_process_id,
                format!("{DP} Transfer process not found in dataplane"),
            ),

            DataplaneError::FeatureNotImplemented { feature } => {
                Errors::not_impl(format!("{DP} {feature}"))
            }

            DataplaneError::UnsupportedProtocol { protocol } => {
                Errors::not_impl(format!("{DP} Protocol not supported: {protocol}"))
            }

            DataplaneError::AuthNetworkError { url, reason } => Errors::petition(
                url,
                "POST",
                PetitionFailure::Network,
                format!("{DP} {reason}"),
            ),

            DataplaneError::AuthEndpointError { url, status, body } => {
                let sc = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
                Errors::petition(
                    url,
                    "POST",
                    PetitionFailure::HttpStatus(sc),
                    format!("{DP} {body}"),
                )
                .with_http_code(sc)
            }

            DataplaneError::AuthResponseParseFailed { url, reason } => Errors::petition(
                url,
                "POST",
                PetitionFailure::BodyDeserialization,
                format!("{DP} {reason}"),
            ),

            DataplaneError::ProxyRequestFailed {
                method,
                url,
                reason,
            } => Errors::petition(
                url,
                method,
                PetitionFailure::Network,
                format!("{DP} {reason}"),
            ),

            DataplaneError::PubSubRequestFailed {
                method,
                url,
                reason,
            } => Errors::petition(
                url,
                method,
                PetitionFailure::Network,
                format!("{DP} {reason}"),
            ),

            DataplaneError::InvalidHeaderValue { header, reason } => {
                Errors::format(BadFormat::Sent, format!("{DP} [header={header}] {reason}"))
            }

            DataplaneError::UnexpectedCommand { command } => {
                Errors::crazy(format!("{DP} Unexpected command: {command}"))
            }

            DataplaneError::ConnectorNotAvailable => {
                Errors::crazy(format!("{DP} Connector instance not available"))
            }

            DataplaneError::NoDriverForCombination { role, mode } => {
                Errors::crazy(format!("{DP} No driver for role={role} mode={mode}"))
            }

            DataplaneError::AuthConfigMismatch { expected } => {
                Errors::crazy(format!("{DP} Auth config mismatch: expected {expected}"))
            }

            DataplaneError::WrongInteractionType { expected, found } => Errors::crazy(format!(
                "{DP} Wrong interaction type: expected={expected} found={found}"
            )),

            DataplaneError::MissingTransferContext { detail } => {
                Errors::crazy(format!("{DP} Missing transfer context: {detail}"))
            }

            DataplaneError::PubSubConnectorNotAvailable { operation } => Errors::crazy(format!(
                "{DP} No connector for pubsub operation: {operation}"
            )),

            DataplaneError::RuntimeSerializationFailed { reason } => {
                Errors::crazy(format!("{DP} Runtime serialization failed: {reason}"))
            }

            DataplaneError::InvalidRoleConfig => Errors::crazy(format!(
                "{DP} RoleConfig::NotDefined is not valid in dataplane context"
            )),

            DataplaneError::UnresolvedRuntimePlaceholder {
                operation,
                field,
                placeholder,
            } => Errors::validation(format!(
                "{DP} Unresolved runtime placeholder '{placeholder}' in {operation}.{field}"
            )),

            DataplaneError::InvalidBodyTemplate { operation, reason } => Errors::format(
                BadFormat::Sent,
                format!("{DP} Invalid bodyTemplate for '{operation}': {reason}"),
            ),

            DataplaneError::InvalidRequestUrl {
                operation,
                url,
                reason,
            } => Errors::format(
                BadFormat::Sent,
                format!("{DP} Invalid request URL for '{operation}' ({url}): {reason}"),
            ),
        }
    }
}
