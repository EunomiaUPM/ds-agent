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

use crate::engine::dataplane_manager::dataplane_runtime::ResolvedAuthCredentials;
use crate::errors::DataplaneError;
use axum::body::Bytes;
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use connector::ApiKeyLocation;
use std::str::FromStr;
use ymir_core::client::{ClientTrait, TraceContext};
use ymir_core::errors::Outcome;
use ymir_core::types::http::{Method, Response, StreamBody};

/// Forwarding of proxied requests to the upstream with resolved connector credentials.
pub struct HttpProxyDriver;

impl HttpProxyDriver {
    /// Builds auth headers and (for query-param API keys) extra query parameters
    /// from already-resolved credentials.
    ///
    /// Returns `(extra_headers, query_params)`.
    pub fn build_auth_artifacts(
        credentials: &ResolvedAuthCredentials,
    ) -> Outcome<(HeaderMap, Vec<(String, String)>)> {
        let mut headers = HeaderMap::new();
        let mut query_params: Vec<(String, String)> = Vec::new();

        match credentials {
            ResolvedAuthCredentials::NoAuth => {}

            ResolvedAuthCredentials::BearerToken { token } => {
                let value = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| {
                    DataplaneError::InvalidHeaderValue {
                        header: "Authorization".to_string(),
                        reason: e.to_string(),
                    }
                })?;
                headers.insert(AUTHORIZATION, value);
            }

            ResolvedAuthCredentials::BasicAuth { username, password } => {
                let encoded = BASE64.encode(format!("{username}:{password}"));
                let value = HeaderValue::from_str(&format!("Basic {encoded}")).map_err(|e| {
                    DataplaneError::InvalidHeaderValue {
                        header: "Authorization".to_string(),
                        reason: e.to_string(),
                    }
                })?;
                headers.insert(AUTHORIZATION, value);
            }

            ResolvedAuthCredentials::ApiKey {
                key,
                value,
                location,
            } => match location {
                ApiKeyLocation::Header => {
                    let name = HeaderName::from_str(key).map_err(|e| {
                        DataplaneError::InvalidHeaderValue {
                            header: key.to_string(),
                            reason: e.to_string(),
                        }
                    })?;
                    let hval = HeaderValue::from_str(value).map_err(|e| {
                        DataplaneError::InvalidHeaderValue {
                            header: key.to_string(),
                            reason: e.to_string(),
                        }
                    })?;
                    headers.insert(name, hval);
                }
                ApiKeyLocation::Query => {
                    query_params.push((key.clone(), value.clone()));
                }
            },

            ResolvedAuthCredentials::OAuth2 {
                access_token,
                token_type,
                ..
            } => {
                let value = HeaderValue::from_str(&format!("{token_type} {access_token}"))
                    .map_err(|e| DataplaneError::InvalidHeaderValue {
                        header: "Authorization".to_string(),
                        reason: e.to_string(),
                    })?;
                headers.insert(AUTHORIZATION, value);
            }
        }

        Ok((headers, query_params))
    }

    const REQUEST_HOP_BY_HOP: [&str; 6] = [
        "host",
        "connection",
        "transfer-encoding",
        "te",
        "trailer",
        "upgrade",
    ];

    /// Strips hop-by-hop headers, injects auth headers, and returns an owned URL when query params
    /// were appended (`None` lets the caller borrow `target_url` directly).
    fn prepare_outbound_request(
        target_url: &str,
        headers: &mut HeaderMap,
        credentials: &ResolvedAuthCredentials,
    ) -> Outcome<Option<String>> {
        let (auth_headers, query_params) = Self::build_auth_artifacts(credentials)?;
        let owned_url = if query_params.is_empty() {
            None
        } else {
            let mut url = String::from(target_url);
            url.push(if url.contains('?') { '&' } else { '?' });
            for (idx, (k, v)) in query_params.iter().enumerate() {
                if idx > 0 {
                    url.push('&');
                }
                url.push_str(&urlencoding::encode(k));
                url.push('=');
                url.push_str(&urlencoding::encode(v));
            }
            Some(url)
        };

        for name in Self::REQUEST_HOP_BY_HOP {
            headers.remove(name);
        }
        for (name, value) in &auth_headers {
            headers.insert(name.clone(), value.clone());
        }
        Ok(owned_url)
    }

    /// Forward an HTTP request with owned headers and a streaming body, mutating
    /// headers in place to strip hop-by-hop fields and inject credentials.
    pub async fn forward_owned(
        client: &impl ClientTrait,
        method: Method,
        target_url: &str,
        mut headers: HeaderMap,
        body: StreamBody,
        credentials: &ResolvedAuthCredentials,
    ) -> Outcome<Response> {
        let owned_url = Self::prepare_outbound_request(target_url, &mut headers, credentials)?;
        let final_url = owned_url.as_deref().unwrap_or(target_url);

        let method_str = method.as_str().to_string();
        client
            .stream(method, final_url, Some(headers), body, None)
            .await
            .map_err(|e| {
                DataplaneError::ProxyRequestFailed {
                    method: method_str,
                    url: Self::redact_url_for_error(target_url),
                    reason: e.reason().to_string(),
                }
                .into()
            })
    }

    /// Forward an HTTP request directly through a dedicated `reqwest::Client` (e.g. pinned DNS).
    pub async fn forward_owned_reqwest(
        client: &reqwest::Client,
        method: Method,
        target_url: &str,
        mut headers: HeaderMap,
        body: StreamBody,
        credentials: &ResolvedAuthCredentials,
    ) -> Outcome<Response> {
        let owned_url = Self::prepare_outbound_request(target_url, &mut headers, credentials)?;
        let final_url = owned_url.as_deref().unwrap_or(target_url);
        TraceContext::inject(&mut headers);

        let method_str = method.as_str().to_string();
        client
            .request(method, final_url)
            .headers(headers)
            .body(body)
            .send()
            .await
            .map_err(|e| {
                DataplaneError::ProxyRequestFailed {
                    method: method_str,
                    url: Self::redact_url_for_error(target_url),
                    reason: e.to_string(),
                }
                .into()
            })
    }

    /// Forward an HTTP request to `target_url` (with optional sub-path appended),
    /// injecting auth artifacts derived from `credentials`.
    ///
    /// Incoming client headers are forwarded as-is; auth headers from `credentials`
    /// override any existing `Authorization` header from the client.
    pub async fn forward(
        client: &impl ClientTrait,
        method: Method,
        target_url: &str,
        extra_path: Option<&str>,
        incoming_headers: &HeaderMap,
        body: Bytes,
        credentials: &ResolvedAuthCredentials,
    ) -> Outcome<Response> {
        let owned;
        let url: &str = if let Some(p) = extra_path {
            let mut s = String::with_capacity(target_url.len() + p.len() + 1);
            s.push_str(target_url);
            if !s.ends_with('/') {
                s.push('/');
            }
            s.push_str(p);
            owned = s;
            &owned
        } else {
            target_url
        };

        Self::forward_owned(
            client,
            method,
            url,
            incoming_headers.clone(),
            StreamBody::from(body),
            credentials,
        )
        .await
    }

    fn redact_url_for_error(raw: &str) -> String {
        let Ok(mut parsed) = url::Url::parse(raw) else {
            return "<invalid-url>".to_string();
        };
        if parsed.query().is_some() {
            let redacted: Vec<(String, String)> = parsed
                .query_pairs()
                .map(|(k, v)| {
                    let lower = k.to_ascii_lowercase();
                    if lower.contains("token")
                        || lower.contains("key")
                        || lower.contains("secret")
                        || lower.contains("password")
                        || lower.contains("auth")
                    {
                        (k.into_owned(), "[REDACTED]".to_string())
                    } else {
                        (k.into_owned(), v.into_owned())
                    }
                })
                .collect();
            parsed.query_pairs_mut().clear().extend_pairs(redacted);
        }
        parsed.to_string()
    }
}
