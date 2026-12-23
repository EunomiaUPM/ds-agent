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

//! Wire format of proxy errors. Ingress access failures are handled by common_access.

use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

/// Response header marking a typed Eunomia dataplane error envelope across peer proxies.
pub const DATAPLANE_ERROR_HEADER: &str = "x-eunomia-error-code";

/// Semantic trust-boundary category of a dataplane failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataplaneErrorCategory {
    /// Capability token or access-scope verification failed at the dataplane door.
    Auth,
    /// Transfer process state (`SUSPENDED`, `TERMINATED`, `FINITE` completed, or unknown).
    Lifecycle,
    /// Contract policy or usage-quota enforcement (`DataAccessGate` / PDP / PRP).
    Policy,
    /// Malformed client request (invalid path, traversal attempt, or oversized payload).
    Request,
    /// Sanitized failure talking to the provider's private upstream data source.
    Origin,
    /// Network or protocol error talking to a peer participant's dataplane endpoint.
    Peer,
    /// Internal dataplane configuration or storage lookup failure.
    Internal,
}

/// Canonical JSON error payload emitted by dataplane proxies, safe to relay to peers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataplaneErrorEnvelope {
    /// Stable machine-readable error code (`POLICY_QUOTA_EXHAUSTED`, `POLICY_DENIED`, ...).
    pub error: String,
    /// Semantic failure category.
    pub category: DataplaneErrorCategory,
    /// Dataplane hop where the error originated (`provider_dataplane`, `consumer_dataplane`, `dataplane`).
    pub origin: String,
    /// Intermediate dataplane hop that relayed this envelope (`consumer_dataplane`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// HTTP status code carried with this response.
    pub status: u16,
    /// Safe human-readable summary suitable for peers, CLI clients, and UI banners.
    pub message: String,
    /// Optional safe diagnostic detail (e.g. unmet contract constraint); never raw private backend bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Whether retrying the same request later may succeed without renegotiating or reconfiguring.
    pub retryable: bool,
}

impl DataplaneErrorEnvelope {
    /// Constructs a new typed dataplane error envelope without optional `detail` or `via`.
    pub fn new(
        status: StatusCode,
        error: impl Into<String>,
        category: DataplaneErrorCategory,
        origin: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
    ) -> Self {
        Self {
            error: error.into(),
            category,
            origin: origin.into(),
            via: None,
            status: status.as_u16(),
            message: message.into(),
            detail: None,
            retryable,
        }
    }

    /// Attaches an optional non-empty diagnostic `detail`.
    pub fn with_detail_opt(mut self, detail: Option<String>) -> Self {
        self.detail = detail.and_then(|d| {
            let trimmed = d.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        });
        self
    }

    /// Stamps the intermediate proxy (`consumer_dataplane`) that relayed this error.
    pub fn with_via(mut self, via: impl Into<String>) -> Self {
        self.via = Some(via.into());
        self
    }

    /// Attempts to decode a peer dataplane response body as a canonical [`DataplaneErrorEnvelope`].
    pub fn from_peer_body(
        status: StatusCode,
        has_marker_header: bool,
        body_text: &str,
    ) -> Option<Self> {
        let mut parsed: Self = serde_json::from_str(body_text.trim()).ok()?;
        let looks_canonical = has_marker_header
            || (!parsed.error.trim().is_empty()
                && !parsed.origin.trim().is_empty()
                && !parsed.message.trim().is_empty());
        if !looks_canonical {
            return None;
        }
        parsed.status = status.as_u16();
        Some(parsed)
    }

    /// Formats a scannable `[code=XYZ] message (detail)` string for `TransferEvent` logs and UI parsing.
    pub fn summary_reason(&self) -> String {
        match self.detail.as_deref() {
            Some(detail) if !detail.is_empty() => {
                format!("[code={}] {} ({detail})", self.error, self.message)
            }
            _ => format!("[code={}] {}", self.error, self.message),
        }
    }

    /// Converts this envelope into an HTTP JSON response carrying `x-eunomia-error-code`.
    pub fn into_http_response(self) -> Response {
        let status = StatusCode::from_u16(self.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let code_header = HeaderValue::from_str(&self.error).ok();
        let mut response = (status, axum::Json(self)).into_response();
        if let Some(val) = code_header {
            response
                .headers_mut()
                .insert(HeaderName::from_static(DATAPLANE_ERROR_HEADER), val);
        }
        response
    }
}
