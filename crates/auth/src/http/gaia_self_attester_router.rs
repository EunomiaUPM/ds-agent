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

use std::sync::Arc;

use axum::extract::Query;
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Json, Router};
use common_dsp::routes::auth::gaia;
use ymir_core::errors::AppResult;
use ymir_core::types::access::UserInfo;
use ymir_vc::entities::vc;
use ymir_wallet_client::types::Oid4vcUri;
use ymir_wallet_client::types::PresentRequest;

use crate::modules::GaiaSelfAttesterModule;
use crate::types::gaia::{
    CertificateNumber, ComplianceForm, DispatcherAuthorize, DispatcherExtension, DispatcherOutcome,
    DispatcherQuery, NotaryForm,
};
use crate::types::ResolvedPresentation;

/// Routes of the Gaia-X self-attestation.
pub struct GaiaSelfAttesterRouter {
    gaia: Arc<dyn GaiaSelfAttesterModule>,
}

impl GaiaSelfAttesterRouter {
    // ==========================================================================================
    // Sub-routers
    // ==========================================================================================

    pub fn new(gaia: Arc<dyn GaiaSelfAttesterModule>) -> Self {
        GaiaSelfAttesterRouter { gaia }
    }

    /// Gaia-X self-attestation; mounted behind the OAuth guard.
    pub fn internal(self) -> Router {
        Router::new()
            .route(gaia::GENERATE, post(Self::generate))
            .route(gaia::COMPLIANCE, post(Self::compliance))
            .route(gaia::NOTARY, post(Self::notary))
            .route(gaia::NOTARY_CERTIFICATE, get(Self::certificate_numbers))
            .route(gaia::DISPATCHER, post(Self::dispatcher))
            .route(gaia::DISPATCHER_RESOLVE, post(Self::resolve_dispatcher))
            .route(
                gaia::DISPATCHER_EXTENSIONS,
                get(Self::dispatcher_extensions),
            )
            .route(gaia::DISPATCHER_AUTHORIZE, post(Self::authorize_dispatcher))
            .with_state(self.gaia)
    }

    // ==========================================================================================
    // Internal requests: users, behind the OAuth guard (actions)
    // ==========================================================================================

    async fn generate(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
    ) -> AppResult<()> {
        gaia.generate_gaia_vcs(&user).await
    }

    async fn compliance(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
        Json(form): Json<ComplianceForm>,
    ) -> AppResult<Json<vc::Model>> {
        Ok(Json(gaia.request_compliance(&user, form).await?))
    }

    async fn notary(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
        Json(form): Json<NotaryForm>,
    ) -> AppResult<Json<vc::Model>> {
        Ok(Json(gaia.request_notary(&user, form).await?))
    }

    async fn certificate_numbers(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
    ) -> AppResult<Json<Vec<CertificateNumber>>> {
        Ok(Json(gaia.certificate_numbers(&user).await?))
    }

    async fn dispatcher_extensions(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
        Query(query): Query<DispatcherQuery>,
    ) -> AppResult<Json<Vec<DispatcherExtension>>> {
        Ok(Json(gaia.dispatcher_extensions(&user, &query.url).await?))
    }

    async fn authorize_dispatcher(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
        Json(form): Json<DispatcherAuthorize>,
    ) -> AppResult<Json<Oid4vcUri>> {
        Ok(Json(gaia.authorize_dispatcher(&user, form).await?))
    }

    async fn resolve_dispatcher(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
        Json(payload): Json<Oid4vcUri>,
    ) -> AppResult<Json<ResolvedPresentation>> {
        Ok(Json(gaia.resolve_dispatcher(&user, &payload.uri).await?))
    }

    /// Body: `{ "uri", "choice"? }`; without a choice the wallet chooses.
    async fn dispatcher(
        State(gaia): State<Arc<dyn GaiaSelfAttesterModule>>,
        user: UserInfo,
        Json(present): Json<PresentRequest>,
    ) -> AppResult<Json<DispatcherOutcome>> {
        Ok(Json(gaia.present_to_dispatcher(&user, present).await?))
    }
}
