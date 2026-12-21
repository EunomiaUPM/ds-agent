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

//! The catalogs of the dataspace as the configured Federated Catalog crawled them.

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use common::routes::catalog as routes;
use ymir_core::errors::Errors;
use ymir_core::types::oauth::UserInfo;
use ymir_http::PathId;

use crate::services::federated_catalog::FederatedCatalogView;
use crate::setup::context::AppContext;

#[derive(Clone)]
pub struct FederatedCatalogRouter {
    ctx: Arc<AppContext>,
}

impl FederatedCatalogRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(routes::federated_catalog::ROOT, get(Self::handle_get_all))
            .route(routes::federated_catalog::BY_PEER, get(Self::handle_get))
            .with_state(self)
    }

    /// `{configured, participants}`: without a Federated Catalog in the config, `configured` is
    /// false and the list empty, so the console falls back to the authority.
    async fn handle_get_all(State(state): State<Self>, _user: UserInfo) -> Response {
        let service = state.ctx.federated_catalog();
        match service.get_all().await {
            Ok(participants) => Json(FederatedCatalogView {
                configured: service.is_configured(),
                participants,
            })
            .into_response(),
            Err(e) => e.into_response(),
        }
    }

    /// The participant's DID comes in base64url ([`PathId`]).
    async fn handle_get(
        State(state): State<Self>,
        _user: UserInfo,
        PathId(peer_id): PathId,
    ) -> Response {
        let service = state.ctx.federated_catalog();
        if !service.is_configured() {
            return (StatusCode::NOT_FOUND, "no federated catalog is configured").into_response();
        }
        match service.get(&peer_id).await {
            Ok(Some(entry)) => Json(entry).into_response(),
            Ok(None) => Errors::missing_resource(
                peer_id,
                "the federated catalog holds no catalog of this participant",
            )
            .into_response(),
            Err(e) => e.into_response(),
        }
    }
}
