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

//! Adapter that reads participants from the auth agent over HTTP.

use std::sync::Arc;

use async_trait::async_trait;
use ymir_client::http_client;
use ymir_client::ClientExt;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostSetConfigTrait, Transport};
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_http::extract::PathId;
use ymir_http::routes::fill;
use ymir_vault::VaultTrait;

use common_dsp::routes::auth::mates;
use ymir_data::paginated_spec::Paginated;
use ymir_dataspace::entities::participant;

use super::ParticipantsFacadeTrait;
use crate::facades::service_headers::service_headers;

/// Participants read from the auth agent's `/mates` API ([`mates`]).
///
/// The calls carry no user token yet: the auth agent filters for whoever its identity provider
/// gives (the fixed user with `static`; a 401 with `keycloak`). Propagating the caller is pending.
pub struct ParticipantsRemoteFacade {
    config: ApiAddress,
    /// Where the deployment's service token is read, at each call.
    vault: Arc<dyn VaultTrait>,
}

impl ParticipantsRemoteFacade {
    pub fn new(config: ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self { config, vault }
    }

    /// The auth agent's `/mates` API, under its API version.
    fn base_url(&self) -> String {
        format!(
            "{}{}{}",
            self.config.hosts().url(Transport::Http),
            self.config.api_path(),
            mates::PREFIX
        )
    }
}

#[async_trait]
impl ParticipantsFacadeTrait for ParticipantsRemoteFacade {
    /// `participant_id` is the plain DID; it travels in base64url, as the auth agent expects it in the
    /// path.
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn get_by_id(
        &self,
        _user: &UserInfo,
        participant_id: String,
    ) -> Outcome<participant::Model> {
        let segment = PathId::encode(&participant_id);
        let url = format!("{}{}", self.base_url(), fill(mates::BY_ID, &segment));
        http_client()
            .get_json(&url, service_headers(&*self.vault).await)
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn myself(&self) -> Outcome<participant::Model> {
        let url = format!("{}{}", self.base_url(), mates::MYSELF);
        http_client()
            .get_json(&url, service_headers(&*self.vault).await)
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "auth"))]
    async fn get_all(&self, _user: &UserInfo) -> Outcome<Vec<participant::Model>> {
        let url = format!("{}{}", self.base_url(), mates::ALL);
        let page: Paginated<participant::Model> = http_client()
            .get_json(&url, service_headers(&*self.vault).await)
            .await?;
        Ok(page.items)
    }
}
