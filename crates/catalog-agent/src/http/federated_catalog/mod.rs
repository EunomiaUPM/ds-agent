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

//! The participants of the dataspace the configured Federated Catalog crawled; their catalogs stay
//! behind the grants.

use std::sync::Arc;

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use common::routes::catalog as routes;
use ymir_core::types::oauth::UserInfo;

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
            .with_state(self)
    }

    /// `{configured, participants}`: who the Federated Catalog crawled, never their catalogs, which
    /// a user reads live with a grant. Without a Federated Catalog in the config, `configured` is
    /// false and the list empty, so the console falls back to the authority.
    async fn handle_get_all(State(state): State<Self>, _user: UserInfo) -> Response {
        let service = state.ctx.federated_catalog();
        match service.get_all().await {
            Ok(entries) => Json(FederatedCatalogView {
                configured: service.is_configured(),
                participants: entries.into_iter().map(Into::into).collect(),
            })
            .into_response(),
            Err(e) => e.into_response(),
        }
    }
}
