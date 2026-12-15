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

use crate::engine::dataplane_drivers::proxy::http::HttpProxyDriver;
use crate::engine::dataplane_drivers::DriverPubSubTrait;
use crate::engine::dataplane_manager::dataplane_context::DataplaneContext;
use crate::engine::dataplane_manager::dataplane_proxy::{
    DataplaneProxyIngress, HTTP_LISTENER_PATH,
};
use crate::engine::dataplane_manager::dataplane_runtime::{DataplaneRuntime, RuntimeSecretVault};
use crate::errors::DataplaneError;
use crate::proxy::HttpDataProxy;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use common::config::services::traits::TransferConfigTrait;
use connector::entities::parameters::TemplateMapString;
use connector::{
    HttpSpec, InteractionConfig, KeystoreLookup, ProtocolSpec, RuntimeParametersResolver,
    TemplateVecString,
};
use serde_json::{json, Value};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use ymir_core::client::{ClientExt, ClientTrait};
use ymir_core::errors::Outcome;
use ymir_core::types::http::{HttpBody, Method};
use ymir_http::ssrf::SsrfSafeClient;

enum PreparedPubSubBody {
    None,
    Json(Value),
    Raw(String),
}

pub struct HttpPubSubscriber {
    keystore: Option<Arc<dyn KeystoreLookup>>,
}

impl std::fmt::Debug for HttpPubSubscriber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpPubSubscriber")
            .field("keystore", &self.keystore.is_some())
            .finish()
    }
}

impl HttpPubSubscriber {
    pub fn new(keystore: Option<Arc<dyn KeystoreLookup>>) -> Self {
        Self { keystore }
    }

    /// Builds the relative ingress path exposed to `{{__RUNTIME_INGRESS__}}`, embedding the
    /// per-transfer capability query parameter (`?ingress_token=...`) when configured on the
    /// listener so external webhook callbacks authenticate automatically.
    fn runtime_ingress_path(context: &DataplaneContext) -> String {
        if let Some(proxy) = context.proxy() {
            if let DataplaneProxyIngress::HttpListener { path, token, .. } = proxy.ingress() {
                return match token.as_deref().filter(|t| !t.is_empty()) {
                    Some(tok) => format!("{path}?ingress_token={tok}"),
                    None => path.clone(),
                };
            }
        }
        let dp = &context.dataplane_process().inner.id;
        format!("{HTTP_LISTENER_PATH}{dp}")
    }

    /// Resolves `{{__RUNTIME_SECRET_{...}__}}` placeholders inside `context.runtime()` when a
    /// keystore lookup is attached.
    async fn resolved_runtime(
        &self,
        context: &DataplaneContext,
        user_id: &str,
    ) -> DataplaneRuntime {
        let rt = context.runtime().cloned().unwrap_or_default();
        match &self.keystore {
            Some(ks) => RuntimeSecretVault::resolve_with_lookup(rt, ks, user_id).await,
            None => rt,
        }
    }

    /// Validates the active `HttpSpec`, resolves auth artifacts, and returns
    /// `(method, url, headers, body)` for outbound execution.
    fn prepare_request(
        operation: &str,
        spec: &HttpSpec,
        runtime: &DataplaneRuntime,
        default_method: &str,
    ) -> Outcome<(String, String, Option<HeaderMap>, PreparedPubSubBody)> {
        if let Some((field, placeholder)) =
            RuntimeParametersResolver::find_unresolved_in_http_spec(spec)
                .into_iter()
                .next()
        {
            return Err(DataplaneError::UnresolvedRuntimePlaceholder {
                operation: operation.to_string(),
                field,
                placeholder,
            }
            .into());
        }

        let mut url = spec.url_template.clone();
        let method = match &spec.method {
            TemplateVecString::Value(v) => v
                .first()
                .map(|s| s.to_uppercase())
                .unwrap_or_else(|| default_method.to_string()),
            TemplateVecString::Template(m) => m.to_uppercase(),
        };

        let (auth_headers, query_params) = HttpProxyDriver::build_auth_artifacts(&runtime.auth)?;
        if !query_params.is_empty() {
            let sep = if url.contains('?') { '&' } else { '?' };
            let qs = query_params
                .iter()
                .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
                .collect::<Vec<_>>()
                .join("&");
            url.push(sep);
            url.push_str(&qs);
        }

        let parsed_url = url::Url::parse(&url).map_err(|e| DataplaneError::InvalidRequestUrl {
            operation: operation.to_string(),
            url: Self::redact_url(&url),
            reason: e.to_string(),
        })?;
        if !matches!(parsed_url.scheme(), "http" | "https") {
            return Err(DataplaneError::InvalidRequestUrl {
                operation: operation.to_string(),
                url: Self::redact_url(&url),
                reason: format!("unsupported URL scheme '{}'", parsed_url.scheme()),
            }
            .into());
        }

        let mut headers = HeaderMap::new();
        if let Some(TemplateMapString::Value(spec_headers)) = &spec.headers {
            for (k, v) in spec_headers {
                let name =
                    HeaderName::from_str(k).map_err(|e| DataplaneError::InvalidHeaderValue {
                        header: k.clone(),
                        reason: e.to_string(),
                    })?;
                let val =
                    HeaderValue::from_str(v).map_err(|e| DataplaneError::InvalidHeaderValue {
                        header: k.clone(),
                        reason: e.to_string(),
                    })?;
                headers.insert(name, val);
            }
        }
        for (name, val) in auth_headers.iter() {
            headers.insert(name.clone(), val.clone());
        }

        let body = match spec.body_template.as_ref().filter(|s| !s.is_empty()) {
            None => PreparedPubSubBody::None,
            Some(raw) if Self::expects_json_body(&headers) => {
                let parsed =
                    serde_json::from_str(raw).map_err(|e| DataplaneError::InvalidBodyTemplate {
                        operation: operation.to_string(),
                        reason: e.to_string(),
                    })?;
                PreparedPubSubBody::Json(parsed)
            }
            Some(raw) => PreparedPubSubBody::Raw(raw.clone()),
        };

        let headers_opt = if headers.is_empty() {
            None
        } else {
            Some(headers)
        };
        Ok((method, url, headers_opt, body))
    }

    fn expects_json_body(headers: &HeaderMap) -> bool {
        let Some(raw) = headers.get(CONTENT_TYPE) else {
            return true;
        };
        let Ok(value) = raw.to_str() else {
            return true;
        };
        let media_type = value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        media_type.is_empty() || media_type == "application/json" || media_type.ends_with("+json")
    }

    fn build_client(context: &DataplaneContext) -> SsrfSafeClient {
        let cfg = context.config();
        SsrfSafeClient::new(
            cfg.proxy_allow_private_egress(),
            cfg.proxy_accept_invalid_certs(),
            Duration::from_secs(15),
        )
    }

    async fn send_custom_request(
        client: &SsrfSafeClient,
        http_method: Method,
        method_name: &str,
        url: &str,
        safe_url: &str,
        headers: Option<HeaderMap>,
        http_body: HttpBody,
    ) -> Outcome<Value> {
        let resp = client
            .request(http_method, url, headers, http_body)
            .await
            .map_err(|e| DataplaneError::PubSubRequestFailed {
                method: method_name.to_string(),
                url: safe_url.to_string(),
                reason: e.reason().to_string(),
            })?;
        if !resp.status().is_success() {
            let status = resp.status();
            return Err(DataplaneError::PubSubRequestFailed {
                method: method_name.to_string(),
                url: safe_url.to_string(),
                reason: format!("HTTP {status}"),
            }
            .into());
        }
        let text = resp.text().await.unwrap_or_default();
        if text.trim().is_empty() {
            Ok(Value::Null)
        } else {
            Ok(serde_json::from_str::<Value>(&text).unwrap_or(Value::String(text)))
        }
    }

    async fn execute_http(
        client: &SsrfSafeClient,
        method: &str,
        url: &str,
        headers: Option<HeaderMap>,
        body: PreparedPubSubBody,
    ) -> Outcome<Value> {
        let safe_url = Self::redact_url(url);

        match method {
            "POST" => match body {
                PreparedPubSubBody::Raw(raw) => {
                    Self::send_custom_request(
                        client,
                        Method::POST,
                        method,
                        url,
                        &safe_url,
                        headers,
                        HttpBody::Raw(raw),
                    )
                    .await
                }
                PreparedPubSubBody::Json(b) => {
                    client.post_json(url, headers, &b).await.map_err(|e| {
                        DataplaneError::PubSubRequestFailed {
                            method: "POST".to_string(),
                            url: safe_url,
                            reason: e.reason().to_string(),
                        }
                        .into()
                    })
                }
                PreparedPubSubBody::None => client
                    .post_json(url, headers, &json!({}))
                    .await
                    .map_err(|e| {
                        DataplaneError::PubSubRequestFailed {
                            method: "POST".to_string(),
                            url: safe_url,
                            reason: e.reason().to_string(),
                        }
                        .into()
                    }),
            },
            "PUT" => match body {
                PreparedPubSubBody::Raw(raw) => {
                    Self::send_custom_request(
                        client,
                        Method::PUT,
                        method,
                        url,
                        &safe_url,
                        headers,
                        HttpBody::Raw(raw),
                    )
                    .await
                }
                PreparedPubSubBody::Json(b) => {
                    client.put_json(url, headers, &b).await.map_err(|e| {
                        DataplaneError::PubSubRequestFailed {
                            method: "PUT".to_string(),
                            url: safe_url,
                            reason: e.reason().to_string(),
                        }
                        .into()
                    })
                }
                PreparedPubSubBody::None => client
                    .put_json(url, headers, &json!({}))
                    .await
                    .map_err(|e| {
                        DataplaneError::PubSubRequestFailed {
                            method: "PUT".to_string(),
                            url: safe_url,
                            reason: e.reason().to_string(),
                        }
                        .into()
                    }),
            },
            "DELETE" => match body {
                PreparedPubSubBody::None => {
                    client.delete_ok(url, headers).await.map_err(|e| {
                        DataplaneError::PubSubRequestFailed {
                            method: "DELETE".to_string(),
                            url: safe_url,
                            reason: e.reason().to_string(),
                        }
                    })?;
                    Ok(Value::Null)
                }
                PreparedPubSubBody::Json(b) => {
                    Self::send_custom_request(
                        client,
                        Method::DELETE,
                        method,
                        url,
                        &safe_url,
                        headers,
                        HttpBody::Json(b),
                    )
                    .await
                }
                PreparedPubSubBody::Raw(raw) => {
                    Self::send_custom_request(
                        client,
                        Method::DELETE,
                        method,
                        url,
                        &safe_url,
                        headers,
                        HttpBody::Raw(raw),
                    )
                    .await
                }
            },
            "GET" => client.get_json(url, headers).await.map_err(|e| {
                DataplaneError::PubSubRequestFailed {
                    method: "GET".to_string(),
                    url: safe_url,
                    reason: e.reason().to_string(),
                }
                .into()
            }),
            other => Err(DataplaneError::UnsupportedProtocol {
                protocol: format!("HTTP method {other}"),
            }
            .into()),
        }
    }

    fn redact_url(raw: &str) -> String {
        HttpDataProxy::redact_url(raw)
    }
}

#[async_trait::async_trait]
impl DriverPubSubTrait for HttpPubSubscriber {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "data-endpoint"))]
    async fn subscribe(&self, context: &DataplaneContext) -> Outcome<DataplaneContext> {
        let connector = context.connector_instance().ok_or_else(|| {
            DataplaneError::PubSubConnectorNotAvailable {
                operation: "subscribe".to_string(),
            }
        })?;

        let ingress_url = Self::runtime_ingress_path(context);
        let resolved_rt = self.resolved_runtime(context, &connector.user_id).await;
        let runtime_value = serde_json::to_value(&resolved_rt)?;
        let mut resolver = RuntimeParametersResolver::new(connector, &runtime_value)
            .with_ingress(Some(&ingress_url));
        if let Some(ks) = &self.keystore {
            resolver = resolver.with_keystore(ks.clone(), &connector.user_id);
        }
        let resolved_connector = resolver.resolve().await?;
        let push_lifecycle = match &resolved_connector.interaction {
            InteractionConfig::Push(p) => p,
            _ => {
                return Err(DataplaneError::WrongInteractionType {
                    expected: "Push".to_string(),
                    found: "other".to_string(),
                }
                .into())
            }
        };
        let http_spec = match &push_lifecycle.subscribe {
            ProtocolSpec::Http(spec) => spec,
            _ => {
                return Err(DataplaneError::UnsupportedProtocol {
                    protocol: "non-HTTP subscribe".to_string(),
                }
                .into())
            }
        };

        let (method, url, headers, body) =
            Self::prepare_request("subscribe", http_spec, &resolved_rt, "POST")?;
        let client = Self::build_client(context);
        let response = Self::execute_http(&client, &method, &url, headers, body).await?;

        let mut ctx = context.clone();
        let mut runtime = ctx.runtime().cloned().unwrap_or_default();
        runtime.subscription = response;
        ctx.set_runtime(runtime);
        Ok(ctx)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "data-endpoint"))]
    async fn unsubscribe(&self, context: &DataplaneContext) -> Outcome<DataplaneContext> {
        let connector = context.connector_instance().ok_or_else(|| {
            DataplaneError::PubSubConnectorNotAvailable {
                operation: "unsubscribe".to_string(),
            }
        })?;
        match &connector.interaction {
            InteractionConfig::Push(_) => {}
            _ => {
                return Err(DataplaneError::WrongInteractionType {
                    expected: "Push".to_string(),
                    found: "other".to_string(),
                }
                .into())
            }
        };

        let ingress_url = Self::runtime_ingress_path(context);
        let resolved_rt = self.resolved_runtime(context, &connector.user_id).await;
        let runtime_value = serde_json::to_value(&resolved_rt)?;
        let mut resolver = RuntimeParametersResolver::new(connector, &runtime_value)
            .with_ingress(Some(&ingress_url));
        if let Some(ks) = &self.keystore {
            resolver = resolver.with_keystore(ks.clone(), &connector.user_id);
        }
        let current_instance = resolver.resolve().await?;

        let resolved_push = match &current_instance.interaction {
            InteractionConfig::Push(p) => p,
            _ => {
                return Err(DataplaneError::WrongInteractionType {
                    expected: "Push".to_string(),
                    found: "other".to_string(),
                }
                .into())
            }
        };
        // `unsubscribe` is optional in `PushLifecycle`: when `None`, nothing needs tearing down.
        let Some(unsub_spec) = &resolved_push.unsubscribe else {
            return Ok(context.clone());
        };
        let ProtocolSpec::Http(resolved_http) = unsub_spec else {
            return Err(DataplaneError::UnsupportedProtocol {
                protocol: "non-HTTP unsubscribe".to_string(),
            }
            .into());
        };

        let (method, url, headers, body) =
            Self::prepare_request("unsubscribe", resolved_http, &resolved_rt, "DELETE")?;
        let client = Self::build_client(context);
        let response = Self::execute_http(&client, &method, &url, headers, body).await?;

        let mut ctx = context.clone();
        let mut runtime = ctx.runtime().cloned().unwrap_or_default();
        runtime.unsubscription = response;
        ctx.set_runtime(runtime);
        Ok(ctx)
    }
}
