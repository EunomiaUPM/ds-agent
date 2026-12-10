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

//! Routes of the well-known surface and its RPC.

use std::sync::Arc;

use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, Path, State};
use axum::middleware::from_fn_with_state;
use axum::routing::{get, post};
use axum::{Json, Router};
use ymir_core::errors::AppResult;
use ymir_core::types::oauth::UserInfo;
use ymir_http::extract::extract_payload;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;
use ymir_oauth::OauthHttpMiddleware;

use crate::dsp_common::well_known_types::{Version, VersionPath, VersionResponse};
use crate::well_known::dspace_version::dspace_version::WellKnownDSpaceVersionService;
use crate::well_known::dspace_version::WellKnownDSpaceVersionTrait;
use crate::well_known::rpc::{WellKnownRPCRequest, WellKnownRPCTrait};

/// Routes `/.well-known/dspace-version` and the OAuth-guarded RPC lookups of a peer's version.
#[derive(Clone)]
pub struct WellKnownRouter {
    pub dspace_version_service: WellKnownDSpaceVersionService,
    pub dspace_version_rpc: Arc<dyn WellKnownRPCTrait>,
    validator: Arc<dyn OauthTokenValidatorTrait>,
}

impl FromRef<WellKnownRouter> for Arc<dyn WellKnownRPCTrait> {
    fn from_ref(state: &WellKnownRouter) -> Self {
        state.dspace_version_rpc.clone()
    }
}

impl FromRef<WellKnownRouter> for WellKnownDSpaceVersionService {
    fn from_ref(state: &WellKnownRouter) -> Self {
        state.dspace_version_service.clone()
    }
}

impl WellKnownRouter {
    pub fn new(
        dspace_version_service: WellKnownDSpaceVersionService,
        dspace_version_rpc: Arc<dyn WellKnownRPCTrait>,
        validator: Arc<dyn OauthTokenValidatorTrait>,
    ) -> WellKnownRouter {
        WellKnownRouter {
            dspace_version_service,
            dspace_version_rpc,
            validator,
        }
    }

    pub fn router(self) -> Router {
        let guard = from_fn_with_state(self.validator.clone(), OauthHttpMiddleware::run);
        let rpc_routes = Router::new()
            .route(
                "/rpc/.well-known/dspace-version",
                post(Self::handle_post_well_known_version_from_participant),
            )
            .route(
                "/rpc/.well-known/dspace-version/path",
                post(Self::handle_post_well_known_version_from_participant_path),
            )
            .route_layer(guard);

        Router::new()
            .route(
                "/.well-known/dspace-version",
                get(Self::handle_get_well_known_version),
            )
            .route(
                "/.well-known/dspace-version/{version}",
                get(Self::handle_get_well_known_version_version),
            )
            .merge(rpc_routes)
            .with_state(self)
    }

    async fn handle_get_well_known_version(
        State(state): State<WellKnownRouter>,
    ) -> AppResult<Json<VersionResponse>> {
        Ok(Json(state.dspace_version_service.get_dspace_version()?))
    }

    async fn handle_get_well_known_version_version(
        State(state): State<WellKnownRouter>,
        Path(version): Path<String>,
    ) -> AppResult<Json<Version>> {
        Ok(Json(
            state
                .dspace_version_service
                .get_dspace_version_str(&version)?,
        ))
    }

    async fn handle_post_well_known_version_from_participant(
        State(state): State<WellKnownRouter>,
        user: UserInfo,
        input: Result<Json<WellKnownRPCRequest>, JsonRejection>,
    ) -> AppResult<Json<VersionResponse>> {
        let input = extract_payload(input)?;
        let (version, _) = state
            .dspace_version_rpc
            .fetch_dataspace_well_known_as(&user, &input)
            .await?;
        Ok(Json(version))
    }

    async fn handle_post_well_known_version_from_participant_path(
        State(state): State<WellKnownRouter>,
        user: UserInfo,
        input: Result<Json<WellKnownRPCRequest>, JsonRejection>,
    ) -> AppResult<Json<VersionPath>> {
        let input = extract_payload(input)?;
        Ok(Json(
            state
                .dspace_version_rpc
                .fetch_dataspace_current_path_as(&user, &input)
                .await?,
        ))
    }
}
