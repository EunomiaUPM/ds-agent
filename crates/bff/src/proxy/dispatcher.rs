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

//! Path-prefix routing and request forwarding.

use std::time::Duration;

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::HeaderName;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use common::config::services::traits::GatewayConfigTrait;
use common::config::services::GatewayConfig;
use common::config::types::traits::MinKnownConfigTrait;
use common::routes::auth;
use futures_util::TryStreamExt;
use tracing::error;
use uuid::Uuid;
use ymir_config::types::HostType;
use ymir_core::client::ClientTrait;
use ymir_core::types::http::StreamBody;
use ymir_core::utils::stream_client;

/// Upstream calls other than event streams must answer within this time.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Reverse proxy dispatcher with connection pooling and tracing headers.
#[derive(Clone)]
pub struct HttpProxyDispatcher {
    config: GatewayConfig,
}

impl HttpProxyDispatcher {
    /// Builds the routing table from the agent addresses in `config`.
    pub fn new(config: GatewayConfig) -> Self {
        Self { config }
    }

    /// Proxy generic microservice requests matching service prefix.
    pub async fn proxy_request(
        &self,
        service_prefix: String,
        extra_opt: Option<String>,
        req: Request<Body>,
    ) -> Response {
        let (base_url, api_path) = match self.resolve_upstream(&service_prefix) {
            Some(pair) => pair,
            None => return (StatusCode::NOT_FOUND, "service prefix not found").into_response(),
        };

        self.execute(&base_url, &api_path, extra_opt, req).await
    }

    /// Proxy Dataspace Protocol (DSP) version-specific requests.
    pub async fn proxy_dsp_request(
        &self,
        service_prefix: String,
        extra_opt: Option<String>,
        req: Request<Body>,
    ) -> Response {
        let base_url = match service_prefix.as_str() {
            "catalogs" => self.config.catalog().get_host(HostType::Http),
            "negotiations" => self.config.contracts().get_host(HostType::Http),
            "transfers" => self.config.transfer().get_host(HostType::Http),
            _ => return (StatusCode::NOT_FOUND, "dsp service prefix not found").into_response(),
        };

        let api_path = match service_prefix.as_str() {
            "catalogs" => "dsp/current/catalog",
            "negotiations" => "dsp/current/negotiations",
            "transfers" => "dsp/current/transfers",
            _ => return (StatusCode::NOT_FOUND, "dsp path not found").into_response(),
        };

        self.execute(&base_url, api_path, extra_opt, req).await
    }

    /// Proxy well-known RPC requests.
    pub async fn proxy_well_known_rpc_request(
        &self,
        extra: String,
        req: Request<Body>,
    ) -> Response {
        // The gateway only runs inside the monolith, where every agent shares one internal
        // address: the auth agent's reaches it directly, not the public name through the proxy.
        let base_url = self.config.ssi_auth().get_host(HostType::Http);
        let api_path = format!("rpc/.well-known/{extra}");
        self.execute(&base_url, &api_path, None, req).await
    }

    /// The bus's live event stream, with the caller's raw query (a topic pattern) if any.
    pub fn events_stream_url(&self, query: Option<&str>) -> Option<String> {
        let (base, path) = self.resolve_upstream("events")?;
        let mut url = format!(
            "{}/{}/stream",
            base.trim_end_matches('/'),
            path.trim_matches('/')
        );
        if let Some(q) = query.filter(|q| !q.is_empty()) {
            url.push('?');
            url.push_str(q);
        }
        Some(url)
    }

    fn resolve_upstream(&self, prefix: &str) -> Option<(String, String)> {
        match prefix {
            "catalogs" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/catalogs".to_string(),
            )),
            "datasets" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/datasets".to_string(),
            )),
            "data-services" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/data-services".to_string(),
            )),
            "distributions" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/distributions".to_string(),
            )),
            "dataset-series" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/dataset-series".to_string(),
            )),
            "agents" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/agents".to_string(),
            )),
            "catalog-records" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/catalog-records".to_string(),
            )),
            "odrl-policies" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/odrl-policies".to_string(),
            )),
            "policy-templates" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/policy-templates".to_string(),
            )),
            "connector" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/connector".to_string(),
            )),
            "datahub" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/datahub".to_string(),
            )),
            "peer-catalogs" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/peer-catalogs".to_string(),
            )),
            "negotiations" => Some((
                self.config.contracts().get_host(HostType::Http),
                "api/v1/negotiation-agent".to_string(),
            )),
            "transfers" => Some((
                self.config.transfer().get_host(HostType::Http),
                "api/v1/transfer-agent".to_string(),
            )),
            "dataplane" => Some((
                self.config.transfer().get_host(HostType::Http),
                "api/v1/dataplane".to_string(),
            )),
            "mates" => Some(self.ssi_auth_upstream(auth::mates::PREFIX)),
            "wallet" => Some(self.ssi_auth_upstream(auth::wallet::PREFIX)),
            "vc-request" => Some(self.ssi_auth_upstream(auth::vc_request::PREFIX)),
            "peer-connection" | "onboard" => {
                Some(self.ssi_auth_upstream(auth::peer_connection::PREFIX))
            }
            "gate" => Some(self.ssi_auth_upstream(auth::gate::PREFIX)),
            "gaia" => Some(self.ssi_auth_upstream(auth::gaia::PREFIX)),
            "dataset-offerings" => Some((
                self.config.catalog().get_host(HostType::Http),
                "api/v1/catalog-agent/dataset-offerings".to_string(),
            )),
            "events" => Some((
                // The gateway only runs inside the monolith, where every agent shares one internal
                // address: the auth agent's reaches it directly, not the public name through the
                // proxy.
                self.config.ssi_auth().get_host(HostType::Http),
                "api/v1/events".to_string(),
            )),
            "oauth" | "auth" => Some((
                // The gateway only runs inside the monolith, where every agent shares one internal
                // address: the auth agent's reaches it directly, not the public name through the
                // proxy.
                self.config.ssi_auth().get_host(HostType::Http),
                "oauth".to_string(),
            )),
            "well-known" => Some((
                // The gateway only runs inside the monolith, where every agent shares one internal
                // address: the auth agent's reaches it directly, not the public name through the
                // proxy.
                self.config.ssi_auth().get_host(HostType::Http),
                ".well-known".to_string(),
            )),
            "v1" => Some((
                // The gateway only runs inside the monolith, where every agent shares one internal
                // address: the auth agent's reaches it directly, not the public name through the
                // proxy.
                self.config.ssi_auth().get_host(HostType::Http),
                "api/v1".to_string(),
            )),
            _ => None,
        }
    }

    /// Host and path of the SSI auth agent's capability mounted at `prefix`, under the agent's
    /// API version.
    fn ssi_auth_upstream(&self, prefix: &str) -> (String, String) {
        let ssi_auth = self.config.ssi_auth();
        (
            ssi_auth.get_host(HostType::Http),
            format!("{}{}", ssi_auth.get_api_version(), prefix),
        )
    }

    async fn execute(
        &self,
        base_url: &str,
        api_path: &str,
        extra_opt: Option<String>,
        req: Request<Body>,
    ) -> Response {
        let mut target_url = format!(
            "{}/{}",
            base_url.trim_end_matches('/'),
            api_path.trim_matches('/')
        );
        if let Some(extra) = extra_opt {
            let trimmed = extra.trim_matches('/');
            if !trimmed.is_empty() {
                target_url.push('/');
                target_url.push_str(trimmed);
            }
        }

        if let Some(query) = req.uri().query() {
            target_url.push('?');
            target_url.push_str(query);
        }

        let method = req.method().clone();
        let mut headers = req.headers().clone();
        let is_event_stream = headers
            .get(axum::http::header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("text/event-stream"));

        let correlation_id = headers
            .get("x-correlation-id")
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("urn:uuid:{}", Uuid::new_v4()));

        let request_id = Uuid::new_v4().to_string();

        let hop_by_hop = [
            "connection",
            "keep-alive",
            "proxy-authenticate",
            "proxy-authorization",
            "te",
            "trailers",
            "transfer-encoding",
            "upgrade",
            "host",
        ];
        for h in hop_by_hop {
            headers.remove(h);
        }

        if let Ok(v) = HeaderValue::from_str(&correlation_id) {
            headers.insert(HeaderName::from_static("x-correlation-id"), v);
        }
        if let Ok(v) = HeaderValue::from_str(&request_id) {
            headers.insert(HeaderName::from_static("x-request-id"), v);
        }

        let body_stream = http_body_util::BodyStream::new(req.into_body())
            .try_filter_map(|frame| futures_util::future::ready(Ok(frame.into_data().ok())))
            .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync + 'static>);

        // Event streams stay open indefinitely; everything else gets a deadline.
        let timeout = (!is_event_stream).then_some(REQUEST_TIMEOUT);
        match stream_client()
            .stream(
                method,
                &target_url,
                Some(headers),
                StreamBody::wrap_stream(body_stream),
                timeout,
            )
            .await
        {
            Ok(upstream_res) => {
                let status = upstream_res.status();
                let version = upstream_res.version();
                let mut resp_headers = upstream_res.headers().clone();

                for h in hop_by_hop {
                    resp_headers.remove(h);
                }

                if let Ok(v) = HeaderValue::from_str(&correlation_id) {
                    resp_headers.insert(HeaderName::from_static("x-correlation-id"), v);
                }

                let body = Body::from_stream(upstream_res.bytes_stream());
                let mut builder = Response::builder().status(status).version(version);
                if let Some(h_mut) = builder.headers_mut() {
                    *h_mut = resp_headers;
                }
                builder.body(body).unwrap_or_else(|e| {
                    error!(error = %e, "Failed to assemble proxy response");
                    (StatusCode::INTERNAL_SERVER_ERROR, "proxy response error").into_response()
                })
            }
            Err(e) => {
                error!(target = %target_url, error = %e, "Upstream microservice request failed");
                (
                    StatusCode::BAD_GATEWAY,
                    format!("Upstream microservice unreachable: {e}"),
                )
                    .into_response()
            }
        }
    }
}
