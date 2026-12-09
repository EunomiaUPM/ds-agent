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

//! Outbound HTTP client enforcing anti-SSRF DNS pinning, safe redirects, and bounded body reads.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::HeaderMap;
use bytes::BytesMut;
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use reqwest::Client;
use serde::de::DeserializeOwned;
use url::{Host, Url};
use ymir_core::client::{ClientTrait, TraceContext};
use ymir_core::errors::{BadFormat, Errors, Outcome, PetitionFailure};
use ymir_core::types::http::{HttpBody, Method, Response, StreamBody};

use crate::ssrf::dns::{DnsSafetyError, SsrfSafeDnsResolver};

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_MAX_REDIRECTS: usize = 5;

static GLOBAL_SSRF_CLIENT: Lazy<SsrfSafeClient> =
    Lazy::new(|| SsrfSafeClient::new(false, false, DEFAULT_REQUEST_TIMEOUT));

/// Outbound HTTP client implementing `ClientTrait` with IP-pinned anti-SSRF DNS resolution.
#[derive(Clone)]
pub struct SsrfSafeClient {
    client: Client,
    resolver: Arc<SsrfSafeDnsResolver>,
    allow_private_egress: bool,
}

impl SsrfSafeClient {
    /// Process-wide strict anti-SSRF client (`allow_private_egress = false`, strict TLS).
    pub fn global() -> &'static Self {
        &GLOBAL_SSRF_CLIENT
    }

    /// Builds a client with configurable private-egress allowance, TLS verification, and timeout.
    pub fn new(allow_private_egress: bool, accept_invalid_certs: bool, timeout: Duration) -> Self {
        Self::with_resolver(
            allow_private_egress,
            accept_invalid_certs,
            timeout,
            Arc::new(SsrfSafeDnsResolver::system()),
        )
    }

    /// Builds a client backed by a custom `SsrfSafeDnsResolver` (used in deterministic tests).
    pub fn with_resolver(
        allow_private_egress: bool,
        accept_invalid_certs: bool,
        timeout: Duration,
        resolver: Arc<SsrfSafeDnsResolver>,
    ) -> Self {
        let mut builder = Client::builder()
            .tcp_nodelay(true)
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
            .timeout(timeout)
            .danger_accept_invalid_certs(accept_invalid_certs);
        if !allow_private_egress {
            builder = builder
                .dns_resolver(resolver.clone())
                .redirect(SsrfSafeDnsResolver::redirect_policy(DEFAULT_MAX_REDIRECTS));
        }
        Self {
            client: builder
                .build()
                .expect("Failed to build SSRF-safe HTTP client"),
            resolver,
            allow_private_egress,
        }
    }

    /// Validates `url` according to this client's scheme and private-egress settings.
    pub async fn validate_url(&self, url: &str) -> Result<Url, DnsSafetyError> {
        let parsed = Url::parse(url).map_err(|_| DnsSafetyError::ForbiddenHost("invalid URL"))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(DnsSafetyError::ForbiddenHost(
                "unsupported target URL scheme",
            ));
        }
        if parsed.host().is_none() {
            return Err(DnsSafetyError::ForbiddenHost("invalid URL"));
        }
        if self.allow_private_egress {
            return Ok(parsed);
        }
        SsrfSafeDnsResolver::validate_static_url(&parsed)?;
        if let Some(Host::Domain(domain)) = parsed.host() {
            self.resolver.resolve_domain(domain).await?;
        }
        Ok(parsed)
    }

    /// Performs a `GET` and reads at most `max_bytes` from the response body as UTF-8 text.
    pub async fn get_text_bounded(
        &self,
        url: &str,
        headers: Option<HeaderMap>,
        max_bytes: usize,
    ) -> Outcome<String> {
        let bytes = self.get_bytes_bounded(url, headers, max_bytes).await?;
        String::from_utf8(bytes)
            .map_err(|e| Errors::parse("Response body is not valid UTF-8", Some(Box::new(e))))
    }

    /// Performs a `GET` and parses JSON after reading at most `max_bytes` from the response body.
    pub async fn get_json_bounded<T: DeserializeOwned>(
        &self,
        url: &str,
        headers: Option<HeaderMap>,
        max_bytes: usize,
    ) -> Outcome<T> {
        let bytes = self.get_bytes_bounded(url, headers, max_bytes).await?;
        serde_json::from_slice(&bytes)
            .map_err(|e| Errors::parse("Failed to deserialize JSON response", Some(Box::new(e))))
    }

    async fn get_bytes_bounded(
        &self,
        url: &str,
        headers: Option<HeaderMap>,
        max_bytes: usize,
    ) -> Outcome<Vec<u8>> {
        let response = self
            .request(Method::GET, url, headers, HttpBody::None)
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Err(Errors::petition(
                url,
                "GET",
                Some(status),
                PetitionFailure::HttpStatus(status),
                format!("HTTP {status}"),
                None,
            ));
        }
        if let Some(len) = response.content_length() {
            if len > max_bytes as u64 {
                return Err(Errors::format(
                    BadFormat::Received,
                    format!("response exceeds maximum allowed size of {max_bytes} bytes"),
                    None,
                ));
            }
        }
        let mut buf = BytesMut::new();
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| {
                Errors::petition(
                    url,
                    "GET",
                    None,
                    PetitionFailure::Network,
                    "Error reading response stream",
                    Some(Box::new(e)),
                )
            })?;
            if buf.len().saturating_add(chunk.len()) > max_bytes {
                return Err(Errors::format(
                    BadFormat::Received,
                    format!("response exceeds maximum allowed size of {max_bytes} bytes"),
                    None,
                ));
            }
            buf.extend_from_slice(&chunk);
        }
        Ok(buf.to_vec())
    }

    async fn check_target(&self, method: &Method, url: &str) -> Outcome<()> {
        let parsed = Url::parse(url)
            .map_err(|e| Errors::format(BadFormat::Received, format!("invalid URL: {e}"), None))?;
        if !matches!(parsed.scheme(), "http" | "https") || parsed.host().is_none() {
            return Err(Errors::format(
                BadFormat::Received,
                "only absolute http and https URLs are allowed",
                None,
            ));
        }
        if !self.allow_private_egress {
            self.resolver
                .ensure_parsed_url(&parsed)
                .await
                .map_err(|e| match e {
                    Errors::PetitionError { reason, .. } => Errors::petition(
                        url,
                        method.as_str(),
                        None,
                        PetitionFailure::Network,
                        reason,
                        None,
                    ),
                    other => other,
                })?;
        }
        Ok(())
    }
}

#[async_trait]
impl ClientTrait for SsrfSafeClient {
    async fn request(
        &self,
        method: Method,
        url: &str,
        headers: Option<HeaderMap>,
        body: HttpBody,
    ) -> Outcome<Response> {
        self.check_target(&method, url).await?;
        let mut headers = headers.unwrap_or_default();
        TraceContext::inject(&mut headers);
        let req = self.client.request(method.clone(), url).headers(headers);
        let req = match body {
            HttpBody::Json(value) => req.json(&value),
            HttpBody::Raw(s) => req.body(s),
            HttpBody::Bytes(bytes) => req.body(bytes),
            HttpBody::Form(pairs) => {
                let encoded = serde_urlencoded::to_string(&pairs)
                    .map_err(|e| Errors::parse("Unable to encode form body", Some(Box::new(e))))?;
                req.header(
                    reqwest::header::CONTENT_TYPE,
                    "application/x-www-form-urlencoded",
                )
                .body(encoded)
            }
            HttpBody::None => req,
        };
        let response = req.send().await.map_err(|e| {
            Errors::petition(
                url,
                method.as_str(),
                e.status(),
                PetitionFailure::Network,
                e.to_string(),
                Some(Box::new(e)),
            )
        })?;
        if response.status().is_server_error() {
            let status = response.status();
            let text = response.text().await.unwrap_or_default();
            return Err(Errors::petition(
                url,
                method.as_str(),
                Some(status),
                PetitionFailure::HttpStatus(status),
                text,
                None,
            ));
        }
        Ok(response)
    }

    async fn stream(
        &self,
        method: Method,
        url: &str,
        headers: Option<HeaderMap>,
        body: StreamBody,
        timeout: Option<Duration>,
    ) -> Outcome<Response> {
        self.check_target(&method, url).await?;
        let mut headers = headers.unwrap_or_default();
        TraceContext::inject(&mut headers);
        let mut req = self
            .client
            .request(method.clone(), url)
            .headers(headers)
            .body(body);
        if let Some(t) = timeout {
            req = req.timeout(t);
        }
        req.send().await.map_err(|e| {
            Errors::petition(
                url,
                method.as_str(),
                e.status(),
                PetitionFailure::Network,
                e.to_string(),
                Some(Box::new(e)),
            )
        })
    }
}
