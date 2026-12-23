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

//! The federated catalog: what it is and what it lists.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use common_dsp::routes::catalog;
use ymir_core::types::access::UserInfo;

use crate::setup::context::AppContext;

#[derive(Clone)]
pub struct FederationRouter {
    ctx: Arc<AppContext>,
}

impl FederationRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(catalog::federation::ROOT, get(Self::handle_describe))
            .route(catalog::federation::PARTICIPANTS, get(Self::handle_read))
            .with_state(self)
    }

    /// The catalog and the accesses to ask it for; 404 when none is configured.
    async fn handle_describe(State(state): State<Self>, _user: UserInfo) -> Response {
        match state.ctx.federation().describe().await {
            Ok(view) => (StatusCode::OK, Json(view)).into_response(),
            Err(e) => e.into_response(),
        }
    }

    /// The enrolled participants with their crawled catalogs; 403 without read access.
    async fn handle_read(State(state): State<Self>, user: UserInfo) -> Response {
        match state.ctx.federation().read(&user).await {
            Ok(view) => (StatusCode::OK, Json(view)).into_response(),
            Err(e) => e.into_response(),
        }
    }
}
