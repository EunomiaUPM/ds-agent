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

//! The clauses API: what a catalog adds to every offer below it.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use common::routes::catalog as routes;
use serde_json::Value;
use ymir_core::types::oauth::UserInfo;
use ymir_http::extract::{extract_path_urn, extract_payload};

use crate::setup::context::AppContext;

#[derive(Clone)]
pub struct ClauseRouter {
    ctx: Arc<AppContext>,
}

impl ClauseRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                routes::clauses::BY_CATALOG,
                get(Self::handle_get)
                    .put(Self::handle_put)
                    .delete(Self::handle_delete),
            )
            .with_state(self)
    }

    async fn handle_get(
        State(state): State<Self>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> Response {
        let catalog = match extract_path_urn(&id) {
            Ok(catalog) => catalog,
            Err(resp) => return resp.into_response(),
        };
        match state.ctx.clauses().get(&user, &catalog).await {
            Ok(clauses) => Json(clauses).into_response(),
            Err(e) => e.into_response(),
        }
    }

    async fn handle_put(
        State(state): State<Self>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<Value>, JsonRejection>,
    ) -> Response {
        let catalog = match extract_path_urn(&id) {
            Ok(catalog) => catalog,
            Err(resp) => return resp.into_response(),
        };
        let content = match extract_payload(payload) {
            Ok(content) => content,
            Err(e) => return e.into_response(),
        };
        match state.ctx.clauses().put(&user, &catalog, &content).await {
            Ok(clauses) => Json(clauses).into_response(),
            Err(e) => e.into_response(),
        }
    }

    async fn handle_delete(
        State(state): State<Self>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> Response {
        let catalog = match extract_path_urn(&id) {
            Ok(catalog) => catalog,
            Err(resp) => return resp.into_response(),
        };
        match state.ctx.clauses().delete(&user, &catalog).await {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(e) => e.into_response(),
        }
    }
}
