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

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::http::header::RETRY_AFTER;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use common_access::facades::auth::grants::PeerToken;
use common_access::facades::auth::grants::{
    HeldTokenRequest, PeerTokenRequest, PendingTokenRequest,
};
use common_dsp::routes::auth::peer_connection;
use serde_json::Value;
use ymir_core::errors::AppResult;
use ymir_core::types::access::UserInfo;
use ymir_data::paginated_spec::Paginated;
use ymir_data::query::{QueryFilter, QuerySpec};
use ymir_data::repo::traits::sent::SentGrantFilter;
use ymir_gnap::entities::sent_grant;
use ymir_gnap::finish::CallbackBody;
use ymir_http::extract::Extract;
use ymir_http::extract::PathId;
use ymir_oid4vc::entities::sent_verification;
use ymir_wallet_client::types::Oid4vcUri;

use crate::modules::PeerTokenModule;
use crate::types::PresentBody;
use crate::types::ReachProvider;
use crate::types::{ResolvedPresentation, SentGrantView};

pub type PeerConnectorQuery = QuerySpec<SentGrantFilter>;

/// Routes to start and follow onboarding with a peer.
pub struct OnboarderRouter {
    peer_connector: Arc<dyn PeerTokenModule>,
}

impl OnboarderRouter {
    // ==========================================================================================
    // Sub-routers
    // ==========================================================================================

    pub fn new(peer_connector: Arc<dyn PeerTokenModule>) -> Self {
        Self { peer_connector }
    }

    /// GNAP interaction callbacks pushed by the peer's authorization server.
    pub fn external(&self) -> Router {
        Router::new()
            .route(
                peer_connection::CALLBACK,
                get(Self::get_callback).post(Self::post_callback),
            )
            .with_state(self.peer_connector.clone())
    }

    /// User routes to start and follow onboarding; mounted behind the OAuth guard.
    pub fn internal(&self) -> Router {
        Router::new()
            .route(peer_connection::CONNECT, post(Self::connect))
            .route(peer_connection::REQUEST_ALL, get(Self::get_all))
            .route(
                peer_connection::REQUEST,
                get(Self::get_one).delete(Self::disconnect),
            )
            .route(
                peer_connection::REQUEST_DETAILS,
                get(Self::get_one_with_details),
            )
            .route(peer_connection::REQUEST_ACCESS, post(Self::request_access))
            .route(peer_connection::OID4VP, post(Self::manage_oid4vp))
            .route(peer_connection::OID4VP_RESOLVE, post(Self::resolve_oid4vp))
            .route(peer_connection::OID4VP_PRESENT, post(Self::present_oid4vp))
            .route(peer_connection::OID4VP_REFUSE, post(Self::refuse_oid4vp))
            .route(peer_connection::TOKEN, post(Self::peer_token))
            .route(
                peer_connection::TOKEN_REFRESH,
                post(Self::refresh_peer_token),
            )
            .route(
                peer_connection::TOKEN_PENDING,
                post(Self::pending_peer_token),
            )
            .route(peer_connection::TOKEN_HELD, post(Self::held_peer_token))
            .with_state(self.peer_connector.clone())
    }

    // ==========================================================================================
    // External requests: peers, authorities and wallets, authenticated by the protocol (no user)
    // ==========================================================================================

    async fn get_callback(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        Path(id): Path<String>,
        Query(params): Query<CallbackBody>,
    ) -> AppResult<()> {
        peer_connector.manage_interaction_finish(&id, params).await
    }

    async fn post_callback(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        Path(id): Path<String>,
        payload: Result<Json<CallbackBody>, JsonRejection>,
    ) -> AppResult<()> {
        let payload = Extract::payload(payload)?;
        peer_connector.manage_interaction_finish(&id, payload).await
    }

    // ==========================================================================================
    // Internal requests: users, behind the OAuth guard (queries)
    // ==========================================================================================

    async fn get_all(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Query(query): Query<PeerConnectorQuery>,
    ) -> AppResult<Json<Paginated<SentGrantView>>> {
        query.filter.validate()?;
        Ok(Json(
            peer_connector
                .get_all(&user, &query.filter, &query.page, &query.sort)
                .await?,
        ))
    }

    async fn get_one(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> AppResult<Json<sent_grant::Model>> {
        Ok(Json(peer_connector.get_by_id(&user, &id).await?))
    }

    async fn disconnect(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> AppResult<StatusCode> {
        peer_connector.disconnect(&user, &id).await?;
        Ok(StatusCode::NO_CONTENT)
    }

    async fn get_one_with_details(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> AppResult<Json<Value>> {
        Ok(Json(
            peer_connector.get_by_id_with_details(&user, &id).await?,
        ))
    }

    /// The caller's token towards peer `id` (in base64url, see `ymir_http::extract::PathId`), for the grants
    /// facade: `200` with the token, or `202` while the grant obtained for it completes.
    async fn peer_token(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<PeerTokenRequest>, JsonRejection>,
    ) -> AppResult<Response> {
        let id = PathId::decode(&id)?;
        let payload = Extract::payload(payload)?;
        let token = peer_connector
            .peer_token(&user, &id, &payload.need, payload.requested)
            .await?;
        Ok(Self::token_response(token))
    }

    /// How the caller's pending grant with peer `id` goes: `200` with the token, `202` while it is
    /// pending and `403` once it ends without access.
    async fn pending_peer_token(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<PendingTokenRequest>, JsonRejection>,
    ) -> AppResult<Response> {
        let id = PathId::decode(&id)?;
        let payload = Extract::payload(payload)?;
        let token = peer_connector
            .pending_peer_token(&user, &id, &payload.need)
            .await?;
        Ok(Self::token_response(token))
    }

    async fn refresh_peer_token(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<PeerTokenRequest>, JsonRejection>,
    ) -> AppResult<Response> {
        let id = PathId::decode(&id)?;
        let payload = Extract::payload(payload)?;
        let token = peer_connector
            .refresh_peer_token(&user, &id, &payload.need, payload.requested)
            .await?;
        Ok(Self::token_response(token))
    }

    /// The token the caller already holds towards peer `id`, or `null` if none covers the need.
    async fn held_peer_token(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<HeldTokenRequest>, JsonRejection>,
    ) -> AppResult<Json<Option<String>>> {
        let id = PathId::decode(&id)?;
        let payload = Extract::payload(payload)?;
        let token = peer_connector
            .held_peer_token(&user, &id, &payload.need)
            .await?;
        Ok(Json(token))
    }

    // ==========================================================================================
    // Internal requests: users, behind the OAuth guard (actions)
    // ==========================================================================================

    async fn connect(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        payload: Result<Json<ReachProvider>, JsonRejection>,
    ) -> AppResult<Json<Value>> {
        let payload = Extract::payload(payload)?;
        let id = peer_connector.req_peer_connection(&user, payload).await?;
        Ok(Json(serde_json::json!({ "id": id })))
    }

    async fn manage_oid4vp(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<Oid4vcUri>, JsonRejection>,
    ) -> AppResult<Json<sent_verification::Model>> {
        let payload = Extract::payload(payload)?;
        Ok(Json(
            peer_connector.process_oid4vp(&user, &id, payload).await?,
        ))
    }

    async fn request_access(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        payload: Result<Json<Value>, JsonRejection>,
    ) -> AppResult<Json<Value>> {
        let payload = Extract::payload(payload)?;
        let dataset = payload["dataset"].as_str();
        let pending = peer_connector.request_access(&user, &id, dataset).await?;
        Ok(Json(serde_json::json!({ "pending": pending })))
    }

    async fn resolve_oid4vp(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> AppResult<Json<ResolvedPresentation>> {
        Ok(Json(peer_connector.resolve_oid4vp(&user, &id).await?))
    }

    /// Body (optional): `{ "choice": { query id: [vc id] } }`; without it the wallet chooses.
    async fn present_oid4vp(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
        body: Option<Json<PresentBody>>,
    ) -> AppResult<Json<sent_verification::Model>> {
        let choice = body.and_then(|Json(body)| body.choice);
        Ok(Json(
            peer_connector.present_oid4vp(&user, &id, choice).await?,
        ))
    }

    async fn refuse_oid4vp(
        State(peer_connector): State<Arc<dyn PeerTokenModule>>,
        user: UserInfo,
        Path(id): Path<String>,
    ) -> AppResult<()> {
        peer_connector.refuse_oid4vp(&user, &id).await
    }

    fn token_response(token: PeerToken) -> Response {
        match token {
            PeerToken::Ready(token) => Json(token).into_response(),
            PeerToken::Pending => (StatusCode::ACCEPTED, [(RETRY_AFTER, "1")]).into_response(),
        }
    }
}
