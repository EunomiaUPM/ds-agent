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

//! Browser helpers fetching public documents of remote connectors, which CORS would block.

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use common::ssrf::SsrfSafeClient;
use serde_json::Value;
use ymir_core::errors::Errors;

pub struct DiscoveryHandlers;

impl DiscoveryHandlers {
    /// Maximum size of a peer discovery document fetched on behalf of the browser (2 MiB).
    const MAX_DISCOVERY_BYTES: usize = 2 * 1024 * 1024;

    /// The DID document a peer publishes, at the root of its host (public: no session needed).
    pub async fn did_json(Path(url): Path<String>) -> Response {
        let target = format!(
            "{}{}",
            url.trim_end_matches('/'),
            ymir_http::routes::wallet::DID_DOC
        );
        Self::fetch_json(&target, "DID document").await
    }

    pub async fn federated_catalog(Path(url): Path<String>) -> Response {
        let target = format!(
            "{}/.well-known/federated-catalog",
            url.trim_end_matches('/')
        );
        Self::fetch_json(&target, "federated catalog").await
    }

    async fn fetch_json(target: &str, what: &str) -> Response {
        match SsrfSafeClient::global()
            .get_json_bounded::<Value>(target, None, Self::MAX_DISCOVERY_BYTES)
            .await
        {
            Ok(json) => Json(json).into_response(),
            Err(Errors::ForbiddenError { reason, .. }) => (
                StatusCode::FORBIDDEN,
                format!("Blocked {what} target: {reason}"),
            )
                .into_response(),
            Err(Errors::FormatError { reason, .. }) => (
                StatusCode::BAD_REQUEST,
                format!("Invalid {what} URL: {reason}"),
            )
                .into_response(),
            Err(e) => (
                StatusCode::BAD_GATEWAY,
                format!("Failed to fetch {what}: {}", e.reason()),
            )
                .into_response(),
        }
    }
}
