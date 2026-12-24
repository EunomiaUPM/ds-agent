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

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::Value;
use ymir_client::SsrfSafeClient;
use ymir_core::errors::Errors;
use ymir_dataspace::PARTICIPANT_LIST_PATH;
use ymir_wallet_client::http::WalletRoutes;

use crate::setup::context::AppContext;

pub struct DiscoveryHandlers;

impl DiscoveryHandlers {
    /// Maximum size of a peer discovery document fetched on behalf of the browser (2 MiB).
    const MAX_DISCOVERY_BYTES: usize = 2 * 1024 * 1024;

    /// The DID document a peer publishes, at the root of its host (public: no session needed).
    pub async fn did_json(State(ctx): State<Arc<AppContext>>, Path(url): Path<String>) -> Response {
        let target = format!("{}{}", url.trim_end_matches('/'), WalletRoutes::DID_DOC);
        Self::fetch_json(&ctx.discovery_client, &target, "DID document").await
    }

    /// The participants of its data space that an authority publishes.
    pub async fn participant_list(
        State(ctx): State<Arc<AppContext>>,
        Path(url): Path<String>,
    ) -> Response {
        let target = format!("{}{PARTICIPANT_LIST_PATH}", url.trim_end_matches('/'));
        Self::fetch_json(&ctx.discovery_client, &target, "list of participants").await
    }

    async fn fetch_json(client: &SsrfSafeClient, target: &str, what: &str) -> Response {
        match client
            .get_json_bounded::<Value>(target, None, Self::MAX_DISCOVERY_BYTES)
            .await
        {
            Ok(json) => Json(json).into_response(),
            // A blocked target is a domain error of class `Forbidden` (`DnsSafetyError`).
            Err(e) if e.info().status_code == StatusCode::FORBIDDEN => (
                StatusCode::FORBIDDEN,
                format!("Blocked {what} target: {}", e.reason()),
            )
                .into_response(),
            Err(e @ Errors::FormatError { .. }) => (
                StatusCode::BAD_REQUEST,
                format!("Invalid {what} URL: {}", e.reason()),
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
