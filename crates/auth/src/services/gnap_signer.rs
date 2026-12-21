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

use axum::http::header::AUTHORIZATION;
use axum::http::HeaderMap;
use ymir_client::{http_client, ClientTrait, HttpBody, Method, Response};
use ymir_core::errors::Outcome;
use ymir_core::utils::{json_headers, ParseHeaderExt};
use ymir_crypto::capabilities::{HttpSig, HttpSigKey, SignedRequest};
use ymir_crypto::dids::{IDENTITY_CERT, IDENTITY_PRIVATE_KEY};
use ymir_crypto::keys::{KeyMaterial, PrivateKey};
use ymir_vault::VaultTrait;

/// Signs this agent's GNAP requests with the identity in the vault: its certificate is the client
/// key, read at each request so a new one is used at once.
pub struct GnapSigner {
    vault: Arc<dyn VaultTrait>,
}

impl GnapSigner {
    pub fn new(vault: Arc<dyn VaultTrait>) -> Self {
        Self { vault }
    }

    /// The agent's certificate, in PEM.
    pub async fn cert(&self) -> Outcome<String> {
        Ok(self.vault.read(&IDENTITY_CERT).await?.text().to_string())
    }

    /// Sends `body` to `url` signed with the agent's key; with `token`, as `GNAP <token>`.
    pub async fn send(
        &self,
        method: Method,
        url: &str,
        body: HttpBody,
        token: Option<&str>,
    ) -> Outcome<Response> {
        let signed = SignedRequest {
            method: method.as_str(),
            url,
            body: body.as_bytes().unwrap_or_default(),
        };
        let headers = self.headers(&signed, token).await?;
        http_client()
            .request(method, url, Some(headers), body)
            .await
    }

    /// The HTTP signature of `method url body`, over JSON headers when there is a body; with
    /// `token`, also `authorization: GNAP <token>`.
    async fn headers(&self, req: &SignedRequest<'_>, token: Option<&str>) -> Outcome<HeaderMap> {
        let material = KeyMaterial::Cert(self.cert().await?);
        let key = PrivateKey::try_from(self.vault.read(&IDENTITY_PRIVATE_KEY).await?)?;
        let authorization = token.map(|token| format!("GNAP {token}"));

        let mut headers = match req.body.is_empty() {
            true => HeaderMap::new(),
            false => json_headers(),
        };
        if let Some(authorization) = &authorization {
            headers.insert(AUTHORIZATION, authorization.parse_header()?);
        }
        let key = HttpSigKey {
            material: &material,
            key: &key,
        };
        let signature = HttpSig::build(&key, req, "application/json", authorization.as_deref())?;
        headers.extend(signature);
        Ok(headers)
    }
}
