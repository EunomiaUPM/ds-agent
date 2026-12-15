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

use crate::engine::dataplane_drivers::DriverAuthenticatorTrait;
use crate::engine::dataplane_manager::dataplane_context::DataplaneContext;
use crate::engine::dataplane_manager::dataplane_runtime::{
    DataplaneRuntime, ResolvedAuthCredentials,
};
use crate::errors::DataplaneError;
use common::config::services::traits::TransferConfigTrait;
use connector::{
    template_runtime_secret_regex, AuthenticationConfig, ConnectorInstanceDto, KeystoreLookup,
    OAuthGrantType, TemplateVecString, TokenExpireAction,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ymir_core::client::ClientTrait;
use ymir_core::errors::Outcome;
use ymir_core::types::http::HttpBody;
use ymir_http::ssrf::SsrfSafeClient;

/// Response body returned by an OAuth 2.0 token endpoint.
#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: Option<u64>,
    refresh_token: Option<String>,
}

#[derive(Default, Clone)]
pub struct OauthAuthenticator {
    keystore: Option<Arc<dyn KeystoreLookup>>,
}

impl std::fmt::Debug for OauthAuthenticator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OauthAuthenticator")
            .field("keystore", &self.keystore.is_some())
            .finish()
    }
}

impl OauthAuthenticator {
    /// Proactive refresh window in seconds before `expires_at`.
    pub const EXPIRY_BUFFER_SECS: u64 = 30;

    pub fn new(keystore: Option<Arc<dyn KeystoreLookup>>) -> Self {
        Self { keystore }
    }

    async fn resolve_secret_placeholders(
        &self,
        raw: String,
        user_id: &str,
        field: &str,
    ) -> Outcome<String> {
        let re = template_runtime_secret_regex();
        if !re.is_match(&raw) {
            return Ok(raw);
        }
        let Some(ks) = &self.keystore else {
            return Err(DataplaneError::UnresolvedRuntimePlaceholder {
                operation: "oauth2_authenticate".to_string(),
                field: field.to_string(),
                placeholder: raw,
            }
            .into());
        };
        let mut resolved = raw.clone();
        for cap in re.captures_iter(&raw) {
            let full = &cap[0];
            let path = &cap[1];
            let Some(val) = ks.get_secret(user_id, path).await else {
                return Err(DataplaneError::UnresolvedRuntimePlaceholder {
                    operation: "oauth2_authenticate".to_string(),
                    field: field.to_string(),
                    placeholder: full.to_string(),
                }
                .into());
            };
            let secret_str = match val {
                serde_json::Value::String(s) => s,
                other => other.to_string(),
            };
            resolved = resolved.replace(full, &secret_str);
        }
        Ok(resolved)
    }

    /// POST to `token_url` with the given form fields and deserialize the response.
    async fn post_token(
        client: &SsrfSafeClient,
        token_url: &str,
        params: &[(&str, &str)],
    ) -> Outcome<TokenResponse> {
        let form: HashMap<String, String> = params
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let resp = client
            .post(token_url, None, HttpBody::Form(form))
            .await
            .map_err(|e| DataplaneError::AuthNetworkError {
                url: token_url.to_string(),
                reason: e.reason().to_string(),
            })?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(DataplaneError::AuthEndpointError {
                url: token_url.to_string(),
                status: status.as_u16(),
                body,
            }
            .into());
        }

        resp.json::<TokenResponse>().await.map_err(|e| {
            DataplaneError::AuthResponseParseFailed {
                url: token_url.to_string(),
                reason: e.to_string(),
            }
            .into()
        })
    }

    /// Full grant flow: dispatches on `grant_type` to build the right form body.
    #[allow(clippy::too_many_arguments)]
    async fn fetch_grant(
        &self,
        client: &SsrfSafeClient,
        user_id: &str,
        grant_type: &OAuthGrantType,
        token_url: &str,
        client_id: &str,
        client_secret: &str,
        scopes: &[String],
    ) -> Outcome<TokenResponse> {
        let scope_str = scopes.join(" ");
        match grant_type {
            OAuthGrantType::ClientCredentials => {
                let mut params = vec![
                    ("grant_type", "client_credentials"),
                    ("client_id", client_id),
                    ("client_secret", client_secret),
                ];
                if !scope_str.is_empty() {
                    params.push(("scope", &scope_str));
                }
                Self::post_token(client, token_url, &params).await
            }
            OAuthGrantType::Password { username, password } => {
                let raw_password = password.resolve().await?;
                let resolved_password = self
                    .resolve_secret_placeholders(raw_password, user_id, "grantType.password")
                    .await?;
                let mut params = vec![
                    ("grant_type", "password"),
                    ("client_id", client_id),
                    ("client_secret", client_secret),
                    ("username", username.as_str()),
                    ("password", resolved_password.as_str()),
                ];
                if !scope_str.is_empty() {
                    params.push(("scope", &scope_str));
                }
                Self::post_token(client, token_url, &params).await
            }
            OAuthGrantType::AuthorizationCode => Err(DataplaneError::FeatureNotImplemented {
                feature: "OAuth2 AuthorizationCode grant (requires browser interaction)"
                    .to_string(),
            }
            .into()),
        }
    }

    /// Refresh-token flow. Returns `Err` if the server rejects the refresh token
    /// so the caller can fall back to a full grant.
    async fn fetch_refresh(
        client: &SsrfSafeClient,
        token_url: &str,
        client_id: &str,
        client_secret: &str,
        refresh_token: &str,
    ) -> Outcome<TokenResponse> {
        let params = vec![
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh_token),
        ];
        Self::post_token(client, token_url, &params).await
    }

    /// Resolve a `TemplateVecString` to a `Vec<String>`.
    fn resolve_scopes(scopes: TemplateVecString) -> Vec<String> {
        match scopes {
            TemplateVecString::Value(v) => v,
            TemplateVecString::Template(t) => {
                tracing::warn!(template = %t, "OAuth2 scopes contain an unresolved template; proceeding with empty scopes");
                vec![]
            }
        }
    }

    fn expires_at_from(expires_in: Option<u64>) -> Option<u64> {
        expires_in.and_then(|secs| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .map(|now| now.as_secs() + secs)
        })
    }

    /// Obtains or refreshes OAuth2 credentials for `connector`, preserving `existing_refresh`
    /// when the IdP does not rotate refresh tokens on `grant_type=refresh_token`.
    pub async fn obtain_credentials(
        &self,
        connector: &ConnectorInstanceDto,
        existing_auth: Option<&ResolvedAuthCredentials>,
        allow_private_egress: bool,
        accept_invalid_certs: bool,
    ) -> Outcome<ResolvedAuthCredentials> {
        let AuthenticationConfig::OAuth2 {
            grant_type,
            token_url,
            client_id,
            client_secret,
            scopes,
            on_token_expire,
        } = connector.authentication_config.clone()
        else {
            return Err(DataplaneError::AuthConfigMismatch {
                expected: "OAuth2".to_string(),
            }
            .into());
        };

        let raw_secret = client_secret.resolve().await?;
        let secret = self
            .resolve_secret_placeholders(raw_secret, &connector.user_id, "clientSecret")
            .await?;
        let scopes_vec = Self::resolve_scopes(scopes);

        let existing_refresh = existing_auth.and_then(|auth| match auth {
            ResolvedAuthCredentials::OAuth2 { refresh_token, .. } => {
                refresh_token.as_deref().map(str::to_string)
            }
            _ => None,
        });

        let client = SsrfSafeClient::new(
            allow_private_egress,
            accept_invalid_certs,
            Duration::from_secs(15),
        );

        let (response, preserved_refresh) = match (&on_token_expire, existing_refresh) {
            (TokenExpireAction::RefreshOrRefetch, Some(rt)) => {
                match Self::fetch_refresh(&client, &token_url, &client_id, &secret, &rt).await {
                    Ok(r) => (r, Some(rt)),
                    Err(_) => (
                        self.fetch_grant(
                            &client,
                            &connector.user_id,
                            &grant_type,
                            &token_url,
                            &client_id,
                            &secret,
                            &scopes_vec,
                        )
                        .await?,
                        None,
                    ),
                }
            }
            _ => (
                self.fetch_grant(
                    &client,
                    &connector.user_id,
                    &grant_type,
                    &token_url,
                    &client_id,
                    &secret,
                    &scopes_vec,
                )
                .await?,
                None,
            ),
        };

        Ok(ResolvedAuthCredentials::OAuth2 {
            access_token: response.access_token,
            token_type: response.token_type,
            expires_at: Self::expires_at_from(response.expires_in),
            refresh_token: response.refresh_token.or(preserved_refresh),
        })
    }
}

#[async_trait::async_trait]
impl DriverAuthenticatorTrait for OauthAuthenticator {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "data-endpoint"))]
    async fn authenticate(&self, context: &DataplaneContext) -> Outcome<DataplaneContext> {
        if let Some(runtime) = context.runtime() {
            if let ResolvedAuthCredentials::OAuth2 { expires_at, .. } = &runtime.auth {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                if expires_at.is_some_and(|exp| exp > now + Self::EXPIRY_BUFFER_SECS) {
                    return Ok(context.clone());
                }
            }
        }

        let connector = context
            .connector_instance()
            .ok_or(DataplaneError::ConnectorNotAvailable)?;
        let cfg = context.config();
        let existing_auth = context.runtime().map(|r| &r.auth);
        let auth = self
            .obtain_credentials(
                connector,
                existing_auth,
                cfg.proxy_allow_private_egress(),
                cfg.proxy_accept_invalid_certs(),
            )
            .await?;

        let mut ctx = context.clone();
        ctx.set_runtime(DataplaneRuntime {
            auth,
            ..context.runtime().cloned().unwrap_or_default()
        });
        Ok(ctx)
    }
}
