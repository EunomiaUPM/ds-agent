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

//! The policies over a catalog or dataset with where each comes from, and the datasets a catalog's
//! policies affect.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use common::routes::catalog as routes;
use ymir_core::types::oauth::UserInfo;
use ymir_data::paginated_spec::Page;
use ymir_http::extract::extract_path_urn;

use crate::setup::context::AppContext;

#[derive(Clone)]
pub struct ResourcePoliciesRouter {
    ctx: Arc<AppContext>,
}

impl ResourcePoliciesRouter {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                routes::resource_policies::BY_RESOURCE,
                get(Self::handle_get),
            )
            .route(
                routes::resource_policies::DEPENDENTS,
                get(Self::handle_dependents),
            )
            .with_state(self)
    }

    async fn handle_get(
        State(state): State<Self>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> Response {
        let resource = match extract_path_urn(&id) {
            Ok(resource) => resource,
            Err(resp) => return resp.into_response(),
        };
        match state
            .ctx
            .resource_policies()
            .of_resource(&user, &resource)
            .await
        {
            Ok(policies) => Json(policies).into_response(),
            Err(e) => e.into_response(),
        }
    }

    async fn handle_dependents(
        State(state): State<Self>,
        user: UserInfo,
        Path(id): Path<String>,
        Query(page): Query<Page>,
    ) -> Response {
        let resource = match extract_path_urn(&id) {
            Ok(resource) => resource,
            Err(resp) => return resp.into_response(),
        };
        match state
            .ctx
            .resource_policies()
            .dependents(&user, &resource, &page)
            .await
        {
            Ok(dependents) => Json(dependents).into_response(),
            Err(e) => e.into_response(),
        }
    }
}
