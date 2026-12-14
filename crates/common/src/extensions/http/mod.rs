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

//! `GET /admin/extensions`: what this process registered, read-only.

pub mod views;

use std::sync::Arc;

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::access::Access;
use crate::extensions::catalogue::Catalogue;
use crate::extensions::http::views::ExtensionsView;

#[derive(Clone)]
pub struct ExtensionsAdminRouter {
    catalogue: Arc<Catalogue>,
}

impl ExtensionsAdminRouter {
    pub fn new(catalogue: Arc<Catalogue>) -> Self {
        Self { catalogue }
    }

    /// The catalogue behind the management doors.
    pub fn router(self, validator: Arc<dyn OauthTokenValidatorTrait>) -> Router {
        Router::new()
            .route("/extensions", get(Self::handle_list))
            .route_layer(Access::management(validator))
            .with_state(self)
    }

    async fn handle_list(State(s): State<Self>) -> Json<ExtensionsView> {
        Json(ExtensionsView::assemble(&s.catalogue))
    }
}
