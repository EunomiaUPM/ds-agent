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

//! Adapter that reads grant tokens from the auth agent over HTTP.

use std::sync::Arc;

use async_trait::async_trait;
use axum::http::StatusCode;
use common_dsp::routes::auth::{gate, peer_connection};
use serde::Serialize;
use serde_json::Value;
use ymir_client::HttpBody;
use ymir_client::{http_client, ResponseExt};
use ymir_client::{ClientExt, ClientTrait};
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostSetConfigTrait, Transport};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_http::extract::PathId;
use ymir_http::routes::fill;
use ymir_vault::VaultTrait;

use super::{
    AuthorizeTokenRequest, GrantsFacadeTrait, HeldTokenRequest, PeerToken, PeerTokenRequest,
    PendingTokenRequest, VerifiedPeer, VerifyTokenRequest,
};
use crate::facades::service_headers::service_headers;

/// Grant tokens through the auth agent's API.
///
/// The calls carry no user token yet: the auth agent sees whoever its identity provider gives
/// (the fixed user with `static`; a 401 with `keycloak`). Propagating the caller is pending.
pub struct GrantsRemoteFacade {
    config: ApiAddress,
    /// Where the deployment's service token is read, at each call.
    vault: Arc<dyn VaultTrait>,
}

impl GrantsRemoteFacade {
    pub fn new(config: ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self { config, vault }
    }

    /// The auth agent's API, under its version.
    fn base_url(&self) -> String {
        format!(
            "{}{}",
            self.config.hosts().url(Transport::Http),
            self.config.api_path()
        )
    }

    fn token_url(&self, route: &str, participant_id: &str) -> String {
        let segment = PathId::encode(participant_id);
        format!(
            "{}{}{}",
            self.base_url(),
            peer_connection::PREFIX,
            fill(route, &segment),
        )
    }

    async fn post_token<B: Serialize + Sync>(
        &self,
        route: &str,
        participant_id: &str,
        body: &B,
    ) -> Outcome<PeerToken> {
        let url = self.token_url(route, participant_id);
        let response = http_client()
            .post(
                &url,
                service_headers(&*self.vault).await,
                HttpBody::json(body)?,
            )
            .await?;
        if response.status() == StatusCode::FORBIDDEN {
            return Err(Self::refusal(response.parse_json().await.ok()));
        }
        let response = response.ensure_success().await?;
        if response.status() == StatusCode::ACCEPTED {
            return Ok(PeerToken::Pending);
        }
        Ok(PeerToken::Ready(response.parse_json().await?))
    }

    /// The refusal the auth agent answers with a 403, as the local facade gives it.
    fn refusal(body: Option<Value>) -> Errors {
        let reason = body
            .as_ref()
            .and_then(|body| body["details"].as_str())
            .unwrap_or("the peer refused the access");
        Errors::forbidden(reason)
    }
}

#[async_trait]
impl GrantsFacadeTrait for GrantsRemoteFacade {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn verify_token(&self, token: String) -> Outcome<VerifiedPeer> {
        let url = format!("{}{}{}", self.base_url(), gate::PREFIX, gate::TOKEN_VERIFY);
        http_client()
            .post_json::<VerifyTokenRequest, VerifiedPeer>(
                &url,
                service_headers(&*self.vault).await,
                &VerifyTokenRequest { token },
            )
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn authorize(&self, token: String, need: AccessNeed) -> Outcome<VerifiedPeer> {
        let url = format!(
            "{}{}{}",
            self.base_url(),
            gate::PREFIX,
            gate::TOKEN_AUTHORIZE
        );
        let body = AuthorizeTokenRequest { token, need };
        http_client()
            .post_json::<AuthorizeTokenRequest, VerifiedPeer>(
                &url,
                service_headers(&*self.vault).await,
                &body,
            )
            .await
    }

    /// `participant_id` is the plain DID; it travels in base64url, as the auth agent expects it
    /// in the path. `user` does not travel yet (see the type's doc): the auth agent answers for
    /// its own caller. `200` carries the token and `202` means it is still pending.
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn peer_token(
        &self,
        _user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        self.post_token(
            peer_connection::TOKEN,
            &participant_id,
            &PeerTokenRequest { need, requested },
        )
        .await
    }

    /// `participant_id` travels as in `peer_token`, and `user` does not travel yet either.
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn pending_peer_token(
        &self,
        _user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
    ) -> Outcome<PeerToken> {
        self.post_token(
            peer_connection::TOKEN_PENDING,
            &participant_id,
            &PendingTokenRequest { need },
        )
        .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn refresh_peer_token(
        &self,
        _user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        self.post_token(
            peer_connection::TOKEN_REFRESH,
            &participant_id,
            &PeerTokenRequest { need, requested },
        )
        .await
    }

    /// `participant_id` travels as in `peer_token`, and `user` does not travel yet either.
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn held_peer_token(
        &self,
        _user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
    ) -> Outcome<Option<String>> {
        let url = self.token_url(peer_connection::TOKEN_HELD, &participant_id);
        http_client()
            .post_json::<HeldTokenRequest, Option<String>>(
                &url,
                service_headers(&*self.vault).await,
                &HeldTokenRequest { need },
            )
            .await
    }
}
