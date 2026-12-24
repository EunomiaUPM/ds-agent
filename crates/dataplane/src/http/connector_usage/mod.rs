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

//! How many transfers use a connector instance, for a catalog in another process.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::routing::get;
use axum::{Json, Router};
use common_dsp::routes::dataplane::connector_instances;
use connector_api::{ActiveTransferGuard, ActiveTransfers};
use ymir_core::errors::AppResult;
use ymir_http::extract::Extract;
use ymir_http::extract::ExtractedHeaders;

/// Route of the transfers under way of an instance, whoever owns them.
#[derive(Clone)]
pub struct ConnectorUsageRouter {
    guard: Arc<dyn ActiveTransferGuard>,
}

impl ConnectorUsageRouter {
    pub fn new(guard: Arc<dyn ActiveTransferGuard>) -> Self {
        Self { guard }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                connector_instances::ACTIVE_TRANSFERS,
                get(Self::handle_count_active_transfers),
            )
            .with_state(self)
    }

    async fn handle_count_active_transfers(
        State(state): State<Self>,
        headers: ExtractedHeaders,
        Path(instance_id): Path<String>,
    ) -> AppResult<(HeaderMap, Json<ActiveTransfers>)> {
        let instance_id = Extract::path_urn(&instance_id)?;
        let active = state.guard.count_active_transfers(&instance_id).await?;
        Ok((headers.response_headers(), Json(ActiveTransfers { active })))
    }
}
