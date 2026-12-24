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

//! Production HTTP data proxy (`HttpDataProxy`) and its Axum routes.

use std::collections::HashMap;
use std::pin::Pin;
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use super::envelope::{DataplaneErrorCategory, DataplaneErrorEnvelope, DATAPLANE_ERROR_HEADER};
use crate::engine::runtime_parameters::KeystoreLookup;
use axum::body::{to_bytes, Body, Bytes};
use axum::extract::{FromRef, FromRequestParts, Path, RawPathParams, Request, State};
use axum::http::header::{CONTENT_LENGTH, TRANSFER_ENCODING};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use chrono::{DateTime, FixedOffset};
use common_access::{Access, Caller, DoorFailure, EntryKind, TransferTokenVerifierTrait};
use common_dsp::routes::dataplane;
use common_dsp::PolicyDecisionOutcome;
use connector_api::TransferLifetime;
use dataplane_spi::entities::DataplaneSignal;
use events::{EventSinkTrait, NoopEventSink};
use futures_util::{Stream, StreamExt};
use hyper::Method;
use reqwest::redirect;
use serde_json::{json, Value};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tracing::{debug, error};
use url::{Host, Url};
use urn::Urn;
use ymir_client::{DnsSafetyError, SsrfSafeDnsResolver, StreamBody};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_core::utils::parse_urn;
use ymir_oauth::OwnedTrait;

use crate::data::factory_trait::DataplaneRepoTrait;
use crate::data::sea_orm::orm::transfer_event::{LogLevel, NewTransferEvent};
use crate::engine::dataplane_drivers::authentication::OAuthTokenRefresher;
use crate::engine::dataplane_drivers::proxy::http::HttpProxyDriver;
use crate::engine::dataplane_manager::dataplane_proxy::{
    DataplaneProxyEgress, DataplaneProxyIngress,
};
use crate::engine::dataplane_manager::dataplane_runtime::{
    DataplaneRuntime, DeliveryPolicy, ResolvedAuthCredentials, RuntimeSecretVault,
};
use crate::entities::dataplane_transfers::{
    DataplaneRole, DataplaneTransferDto, InteractionMode, TransferState,
};
use crate::proxy::audit::ProxyAuditSender;
use crate::proxy::gate::{Admission, DataAccessGate, Denial, UseReservation};
use crate::proxy::http::ingress::IngressAuthPolicy;
use crate::proxy::tracker::{DeliveryTracker, ReserveOutcome};
use crate::services::dataplane_transfers::DataplaneTransferServiceTrait;
use crate::services::events::DataplaneEvents;
use crate::signals::DataplaneSignalSender;

/// Maximum request body we buffer before forwarding upstream (2 MiB).
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;
/// Maximum upstream 4xx/5xx error body logged before truncation (64 KiB).
const MAX_ERROR_BODY_BYTES: usize = 64 * 1024;
/// Cap on establishing the upstream TCP connection.
const UPSTREAM_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Cap on receiving upstream response headers (body streaming continues past this once headers arrive).
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(30);
/// Maximum idle connections and in-flight requests on the data proxy client pool.
const PROXY_CLIENT_CONCURRENCY: usize = 256;
/// Maximum idle connections and concurrent streams to any single upstream host.
const PROXY_PER_HOST_CONCURRENCY: usize = 128;
/// Idle connection keep-alive pool timeout matching `ymir_client::ClientService`.
const PROXY_POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(90);
/// TCP keepalive interval matching `ymir_client::ClientService`.
const PROXY_TCP_KEEPALIVE: Duration = Duration::from_secs(60);
/// Maximum redirects followed on outbound proxy calls when private egress is disabled.
const MAX_PROXY_REDIRECTS: usize = 10;
/// L1 TTL for compiled ingress/egress/credentials metadata.
const ROUTE_CACHE_TTL: Duration = Duration::from_secs(60);
/// Hard cap for in-memory proxy route/bulkhead caches.
const MAX_CACHE_ENTRIES: usize = 1024;

/// Hop-by-hop headers (RFC 7230 §6.1) that must not be relayed end-to-end.
const HOP_BY_HOP_HEADERS: [&str; 8] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Why a caller's path with `..` segments is refused.
const PATH_TRAVERSAL: &str = "path traversal segment '..' is not allowed";

/// Early-exit conditions while proxying, each mapped to an HTTP status.
enum ProxyError {
    NoTransferDoor,
    InvalidEgressConfig,
    UnsupportedEgress,
    InvalidTargetUrl,
    /// The caller's path has `..` segments.
    PathTraversal,
    ForbiddenTarget(&'static str),
    TargetResolutionFailed,
    BodyTooLarge,
    TransferCompleted,
    PolicyDenied(Denial),
    UsesExhausted,
}

impl ProxyError {
    /// The canonical [`DataplaneErrorEnvelope`] of this error, met by `origin`.
    fn envelope(&self, origin: &'static str) -> DataplaneErrorEnvelope {
        match self {
            ProxyError::NoTransferDoor => DataplaneErrorEnvelope::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "DATAPLANE_INTERNAL_ERROR",
                DataplaneErrorCategory::Internal,
                origin,
                "Dataplane transfer context is missing.",
                false,
            ),
            ProxyError::InvalidEgressConfig => DataplaneErrorEnvelope::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "DATAPLANE_CONFIG_ERROR",
                DataplaneErrorCategory::Internal,
                origin,
                "Dataplane egress configuration is missing or invalid.",
                false,
            ),
            ProxyError::UnsupportedEgress => DataplaneErrorEnvelope::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "UNSUPPORTED_EGRESS_PROTOCOL",
                DataplaneErrorCategory::Internal,
                origin,
                "Connector egress protocol is not handled by the HTTP proxy.",
                false,
            ),
            ProxyError::InvalidTargetUrl => DataplaneErrorEnvelope::new(
                StatusCode::BAD_REQUEST,
                "INVALID_TARGET_URL",
                DataplaneErrorCategory::Request,
                origin,
                "Invalid upstream target URL.",
                false,
            ),
            ProxyError::PathTraversal => DataplaneErrorEnvelope::new(
                StatusCode::FORBIDDEN,
                "INVALID_REQUEST_PATH",
                DataplaneErrorCategory::Request,
                origin,
                "Request path contains disallowed traversal segments.",
                false,
            )
            .with_detail_opt(Some(PATH_TRAVERSAL.to_string())),
            ProxyError::ForbiddenTarget(_) => DataplaneErrorEnvelope::new(
                StatusCode::FORBIDDEN,
                "FORBIDDEN_UPSTREAM_TARGET",
                if origin == "consumer_dataplane" {
                    DataplaneErrorCategory::Peer
                } else {
                    DataplaneErrorCategory::Origin
                },
                origin,
                "Upstream target address is not permitted.",
                false,
            ),
            ProxyError::TargetResolutionFailed => DataplaneErrorEnvelope::new(
                StatusCode::BAD_GATEWAY,
                "UPSTREAM_RESOLUTION_FAILED",
                if origin == "consumer_dataplane" {
                    DataplaneErrorCategory::Peer
                } else {
                    DataplaneErrorCategory::Origin
                },
                origin,
                "Unable to resolve upstream target host.",
                true,
            ),
            ProxyError::BodyTooLarge => DataplaneErrorEnvelope::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "PAYLOAD_TOO_LARGE",
                DataplaneErrorCategory::Request,
                origin,
                "Request body exceeds the maximum dataplane payload size.",
                false,
            ),
            ProxyError::TransferCompleted => DataplaneErrorEnvelope::new(
                StatusCode::GONE,
                "FINITE_TRANSFER_COMPLETED",
                DataplaneErrorCategory::Lifecycle,
                "provider_dataplane",
                "Single-shot FINITE transfer has already completed.",
                false,
            ),
            ProxyError::PolicyDenied(Denial::AgreementInactive) => DataplaneErrorEnvelope::new(
                StatusCode::FORBIDDEN,
                "AGREEMENT_INACTIVE",
                DataplaneErrorCategory::Policy,
                "provider_dataplane",
                "The contract agreement is no longer active.",
                false,
            )
            .with_detail_opt(Some(
                "Agreement has expired, been revoked, or is outside its validity window."
                    .to_string(),
            )),
            ProxyError::PolicyDenied(
                denial @ (Denial::AgreementNotLoaded | Denial::UseNotReserved),
            ) => DataplaneErrorEnvelope::new(
                StatusCode::FORBIDDEN,
                "POLICY_UNAVAILABLE",
                DataplaneErrorCategory::Policy,
                "provider_dataplane",
                "Contract policy state could not be verified at this time.",
                true,
            )
            .with_detail_opt(Some(denial.to_string())),
            ProxyError::PolicyDenied(Denial::Policy(reasons)) => DataplaneErrorEnvelope::new(
                StatusCode::FORBIDDEN,
                "POLICY_DENIED",
                DataplaneErrorCategory::Policy,
                "provider_dataplane",
                "Access denied by contract policy.",
                false,
            )
            .with_detail_opt(Some(reasons.join("; "))),
            ProxyError::UsesExhausted => DataplaneErrorEnvelope::new(
                StatusCode::GONE,
                "POLICY_QUOTA_EXHAUSTED",
                DataplaneErrorCategory::Policy,
                "provider_dataplane",
                "Agreement usage quota has been exhausted.",
                false,
            ),
        }
    }
}

/// The parts of the incoming request we forward upstream.
struct OutboundRequest {
    method: Method,
    headers: HeaderMap,
    body_bytes: Bytes,
}

struct ProxyBulkheadPermits {
    _host: OwnedSemaphorePermit,
    _global: OwnedSemaphorePermit,
}

struct ProxyUpstreamResponse {
    response: ymir_client::Response,
    permits: ProxyBulkheadPermits,
}

struct PermitBoundStream<S> {
    inner: S,
    _permits: ProxyBulkheadPermits,
}

impl<S: Stream + Unpin> Stream for PermitBoundStream<S> {
    type Item = S::Item;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Pin::new(&mut self.inner).poll_next(cx)
    }
}

/// Dedicated `reqwest::Client` wrapper with global/per-host concurrency limits and IP-pinned DNS.
struct ProxyHttpClient {
    client: reqwest::Client,
    global_limiter: Arc<Semaphore>,
    host_limiters: RwLock<HashMap<String, Arc<Semaphore>>>,
}

impl ProxyHttpClient {
    fn build(
        accept_invalid_certs: bool,
        allow_private_egress: bool,
        dns_resolver: Arc<SsrfSafeDnsResolver>,
    ) -> Self {
        let mut builder = reqwest::Client::builder()
            .pool_max_idle_per_host(PROXY_PER_HOST_CONCURRENCY)
            .pool_idle_timeout(PROXY_POOL_IDLE_TIMEOUT)
            .tcp_nodelay(true)
            .tcp_keepalive(PROXY_TCP_KEEPALIVE)
            .connect_timeout(UPSTREAM_CONNECT_TIMEOUT)
            .read_timeout(UPSTREAM_TIMEOUT)
            .danger_accept_invalid_certs(accept_invalid_certs);

        if !allow_private_egress {
            builder = builder
                .dns_resolver(dns_resolver)
                .redirect(Self::ssrf_safe_redirect_policy());
        }

        Self {
            client: builder
                .build()
                .expect("Failed to build proxy reqwest client"),
            global_limiter: Arc::new(Semaphore::new(PROXY_CLIENT_CONCURRENCY)),
            host_limiters: RwLock::new(HashMap::new()),
        }
    }

    fn ssrf_safe_redirect_policy() -> redirect::Policy {
        redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= MAX_PROXY_REDIRECTS {
                return attempt.error("too many redirects");
            }
            if let Err(err) = SsrfSafeDnsResolver::validate_static_url(attempt.url()) {
                return attempt.error(err);
            }
            attempt.follow()
        })
    }

    fn host_semaphore(&self, authority: &str) -> Arc<Semaphore> {
        if let Ok(guard) = self.host_limiters.read() {
            if let Some(sem) = guard.get(authority) {
                return sem.clone();
            }
        }
        let sem = Arc::new(Semaphore::new(PROXY_PER_HOST_CONCURRENCY));
        if let Ok(mut guard) = self.host_limiters.write() {
            if guard.len() >= MAX_CACHE_ENTRIES {
                guard.retain(|_, v| Arc::strong_count(v) > 1);
                if guard.len() >= MAX_CACHE_ENTRIES {
                    guard.clear();
                }
            }
            return guard
                .entry(authority.to_string())
                .or_insert_with(|| sem.clone())
                .clone();
        }
        sem
    }

    fn authority_key(target_url: &str) -> String {
        Url::parse(target_url)
            .ok()
            .map(|parsed| {
                let scheme = parsed.scheme();
                let host = parsed.host_str().unwrap_or_default();
                let port = parsed.port_or_known_default().unwrap_or_default();
                format!("{scheme}://{host}:{port}")
            })
            .unwrap_or_else(|| "<invalid>".to_string())
    }

    async fn forward(
        &self,
        method: Method,
        target_url: &str,
        headers: HeaderMap,
        body: StreamBody,
        credentials: &ResolvedAuthCredentials,
    ) -> Outcome<ProxyUpstreamResponse> {
        let host_sem = self.host_semaphore(&Self::authority_key(target_url));
        // Acquire per-host permit before global permit so one slow host cannot starve others,
        // and retain both owned permits until the response body stream reaches EOF.
        let host_permit = host_sem
            .acquire_owned()
            .await
            .map_err(|_| Errors::crazy("Proxy per-host semaphore closed"))?;
        let global_permit = self
            .global_limiter
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| Errors::crazy("Proxy global semaphore closed"))?;
        let method_label = method.as_str().to_string();
        let response = tokio::time::timeout(
            UPSTREAM_TIMEOUT,
            HttpProxyDriver::forward_owned_reqwest(
                &self.client,
                method,
                target_url,
                headers,
                body,
                credentials,
            ),
        )
        .await
        .map_err(|_| crate::errors::DataplaneError::ProxyRequestFailed {
            method: method_label,
            url: HttpDataProxy::redact_url(target_url),
            reason: "timed out waiting for upstream response headers".to_string(),
        })??;
        Ok(ProxyUpstreamResponse {
            response,
            permits: ProxyBulkheadPermits {
                _host: host_permit,
                _global: global_permit,
            },
        })
    }
}

struct CompiledRoute {
    updated_at: Option<DateTime<FixedOffset>>,
    raw_ingress: Value,
    raw_egress: Value,
    raw_flow_control: Option<Value>,
    ingress_auth: IngressAuthPolicy,
    ingress_label: &'static str,
    delivery_policy: DeliveryPolicy,
    runtime: Option<DataplaneRuntime>,
    egress: Option<(DataplaneProxyEgress, &'static str)>,
    cached_at: Instant,
}

impl CompiledRoute {
    fn matches(&self, dp: &DataplaneTransferDto) -> bool {
        if self.cached_at.elapsed() >= ROUTE_CACHE_TTL || self.updated_at != dp.inner.updated_at {
            return false;
        }
        // Tests often set `updated_at: None`; validate structural equality there too.
        if self.updated_at.is_some() {
            return true;
        }
        self.raw_ingress == dp.inner.ingress_config
            && self.raw_egress == dp.inner.egress_config
            && self.raw_flow_control == dp.inner.flow_control
    }
}

struct CachedCredentials {
    updated_at: Option<DateTime<FixedOffset>>,
    raw_egress: Value,
    raw_flow_control: Option<Value>,
    credentials: ResolvedAuthCredentials,
    cached_at: Instant,
}

impl CachedCredentials {
    fn is_valid(&self, dp: &DataplaneTransferDto) -> bool {
        if self.cached_at.elapsed() >= ROUTE_CACHE_TTL || self.updated_at != dp.inner.updated_at {
            return false;
        }
        if self.updated_at.is_none()
            && (self.raw_egress != dp.inner.egress_config
                || self.raw_flow_control != dp.inner.flow_control)
        {
            return false;
        }
        if let ResolvedAuthCredentials::OAuth2 {
            expires_at: Some(exp),
            ..
        } = &self.credentials
        {
            let now = u64::try_from(chrono::Utc::now().timestamp().max(0)).unwrap_or(0);
            return *exp > now.saturating_add(30);
        }
        true
    }
}

#[derive(Default)]
struct ProxyCaches {
    routes: RwLock<HashMap<String, Arc<CompiledRoute>>>,
    creds: RwLock<HashMap<String, CachedCredentials>>,
}

impl ProxyCaches {
    fn get_or_compile_route(&self, dp: &DataplaneTransferDto) -> Arc<CompiledRoute> {
        if let Ok(guard) = self.routes.read() {
            if let Some(entry) = guard.get(&dp.inner.id) {
                if entry.matches(dp) {
                    return entry.clone();
                }
            }
        }
        let compiled = Arc::new(Self::compile_route(dp));
        if let Ok(mut guard) = self.routes.write() {
            if guard.len() >= MAX_CACHE_ENTRIES {
                guard.retain(|_, v| v.cached_at.elapsed() < ROUTE_CACHE_TTL);
                if guard.len() >= MAX_CACHE_ENTRIES {
                    guard.clear();
                }
            }
            guard.insert(dp.inner.id.clone(), compiled.clone());
        }
        compiled
    }

    fn compile_route(dp: &DataplaneTransferDto) -> CompiledRoute {
        let parsed_ingress =
            serde_json::from_value::<DataplaneProxyIngress>(dp.inner.ingress_config.clone()).ok();
        let (ingress_label, ingress_auth) = match parsed_ingress {
            Some(DataplaneProxyIngress::HttpListener {
                token: Some(expected),
                token_type,
                ..
            }) if !expected.is_empty() => {
                let scheme = token_type
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Bearer".to_string());
                (
                    "HttpListener",
                    IngressAuthPolicy::RequireToken {
                        scheme,
                        token: expected,
                    },
                )
            }
            Some(DataplaneProxyIngress::HttpListener { .. }) => {
                ("HttpListener", IngressAuthPolicy::Forbidden)
            }
            Some(DataplaneProxyIngress::NoOp) => ("NoOp", IngressAuthPolicy::Forbidden),
            None => ("Unknown", IngressAuthPolicy::Forbidden),
        };
        let runtime = dp
            .inner
            .flow_control
            .as_ref()
            .and_then(|v| serde_json::from_value::<DataplaneRuntime>(v.clone()).ok());
        let delivery_policy = runtime
            .as_ref()
            .map(|rt| rt.delivery_policy)
            .unwrap_or_default();
        let egress = serde_json::from_value::<DataplaneProxyEgress>(dp.inner.egress_config.clone())
            .ok()
            .map(|parsed| {
                let label = HttpDataProxy::egress_label(&parsed);
                (parsed, label)
            });

        CompiledRoute {
            updated_at: dp.inner.updated_at,
            raw_ingress: dp.inner.ingress_config.clone(),
            raw_egress: dp.inner.egress_config.clone(),
            raw_flow_control: dp.inner.flow_control.clone(),
            ingress_auth,
            ingress_label,
            delivery_policy,
            runtime,
            egress,
            cached_at: Instant::now(),
        }
    }

    fn get_credentials(&self, dp: &DataplaneTransferDto) -> Option<ResolvedAuthCredentials> {
        let guard = self.creds.read().ok()?;
        let entry = guard.get(&dp.inner.id)?;
        entry.is_valid(dp).then(|| entry.credentials.clone())
    }

    fn put_credentials(&self, dp: &DataplaneTransferDto, credentials: ResolvedAuthCredentials) {
        if let Ok(mut guard) = self.creds.write() {
            if guard.len() >= MAX_CACHE_ENTRIES {
                guard.retain(|_, v| v.cached_at.elapsed() < ROUTE_CACHE_TTL);
                if guard.len() >= MAX_CACHE_ENTRIES {
                    guard.clear();
                }
            }
            guard.insert(
                dp.inner.id.clone(),
                CachedCredentials {
                    updated_at: dp.inner.updated_at,
                    raw_egress: dp.inner.egress_config.clone(),
                    raw_flow_control: dp.inner.flow_control.clone(),
                    credentials,
                    cached_at: Instant::now(),
                },
            );
        }
    }

    fn invalidate(&self, dataplane_id: &str) {
        if let Ok(mut guard) = self.routes.write() {
            guard.remove(dataplane_id);
        }
        if let Ok(mut guard) = self.creds.write() {
            guard.remove(dataplane_id);
        }
    }
}

/// Wraps an upstream response body stream for `(Provider, Pull)` `FINITE` transfers so
/// `DataplaneSignal::Completed` fires once the full payload has been yielded to the HTTP server.
struct SignalOnEofStream<E> {
    inner: Pin<Box<dyn Stream<Item = Result<Bytes, E>> + Send>>,
    dataplane_id: String,
    transfer_process_id: Option<Urn>,
    max_retries: u32,
    expected_bytes: Option<u64>,
    delivered_bytes: u64,
    tracker: Arc<DeliveryTracker>,
    signals: DataplaneSignalSender,
    finished: bool,
}

impl<E> SignalOnEofStream<E> {
    fn complete_once(&mut self) {
        if self.finished {
            return;
        }
        self.finished = true;
        let dp_id = self.dataplane_id.clone();
        let tp_id = self.transfer_process_id.clone();
        if let Some(first) = self.tracker.try_complete_finite_slot_sync(&dp_id) {
            if first {
                if let Some(transfer_process_id) = tp_id {
                    self.signals.emit(DataplaneSignal::Completed {
                        transfer_process_id,
                    });
                }
            }
        } else if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let tracker = self.tracker.clone();
            let signals = self.signals.clone();
            handle.spawn(async move {
                if tracker.complete_finite_slot(&dp_id).await {
                    if let Some(transfer_process_id) = tp_id {
                        signals.emit(DataplaneSignal::Completed {
                            transfer_process_id,
                        });
                    }
                }
            });
        }
    }

    /// Charges a pre-EOF abort against `max_retries`; keeps the finite slot locked once exhausted.
    fn record_abort(&mut self, code: &'static str, reason: &'static str) {
        if self.finished {
            return;
        }
        self.finished = true;
        let dp_id = self.dataplane_id.clone();
        let tp_id = self.transfer_process_id.clone();
        let max_retries = self.max_retries;
        if let Some(exceeded) = self
            .tracker
            .try_record_transient_failure_sync(&dp_id, max_retries)
        {
            if exceeded {
                if let Some(transfer_process_id) = tp_id {
                    self.signals.emit(DataplaneSignal::Failed {
                        transfer_process_id,
                        code: code.to_string(),
                        reason: reason.to_string(),
                    });
                }
            } else {
                let _ = self.tracker.try_release_finite_slot_sync(&dp_id);
            }
        } else if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let tracker = self.tracker.clone();
            let signals = self.signals.clone();
            handle.spawn(async move {
                if tracker.record_transient_failure(&dp_id, max_retries).await {
                    if let Some(transfer_process_id) = tp_id {
                        signals.emit(DataplaneSignal::Failed {
                            transfer_process_id,
                            code: code.to_string(),
                            reason: reason.to_string(),
                        });
                    }
                } else {
                    tracker.release_finite_slot(&dp_id).await;
                }
            });
        }
    }
}

impl<E> Stream for SignalOnEofStream<E> {
    type Item = Result<Bytes, E>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.inner.as_mut().poll_next(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Some(Ok(chunk))) => {
                self.delivered_bytes = self
                    .delivered_bytes
                    .saturating_add(u64::try_from(chunk.len()).unwrap_or(u64::MAX));
                // Hyper's HTTP/1.1 `Content-Length` encoder stops polling once `Content-Length`
                // bytes have been yielded (without polling an extra time for `None`).
                if self
                    .expected_bytes
                    .is_some_and(|expected| self.delivered_bytes >= expected)
                {
                    self.complete_once();
                }
                Poll::Ready(Some(Ok(chunk)))
            }
            Poll::Ready(Some(Err(err))) => {
                self.record_abort(
                    "DATAPLANE_STREAM_FAILED",
                    "upstream response stream aborted before EOF",
                );
                Poll::Ready(Some(Err(err)))
            }
            Poll::Ready(None) => {
                self.complete_once();
                Poll::Ready(None)
            }
        }
    }
}

impl<E> Drop for SignalOnEofStream<E> {
    fn drop(&mut self) {
        self.record_abort(
            "DATAPLANE_STREAM_ABORTED",
            "client disconnected before finite EOF",
        );
    }
}

/// HTTP data proxy: validates per-transfer ingress capabilities, enforces anti-SSRF
/// egress rules, resolves outbound credentials, and forwards `/{data_plane_id}/...`.
#[derive(Clone)]
pub struct HttpDataProxy {
    client: Arc<ProxyHttpClient>,
    dns_resolver: Arc<SsrfSafeDnsResolver>,
    dataplane_service: Arc<dyn DataplaneTransferServiceTrait>,
    repo: Arc<dyn DataplaneRepoTrait>,
    keystore: Option<Arc<dyn KeystoreLookup>>,
    oauth_refresher: Option<Arc<OAuthTokenRefresher>>,
    accept_invalid_certs: bool,
    allow_private_egress: bool,
    signals: DataplaneSignalSender,
    tracker: Arc<DeliveryTracker>,
    events: DataplaneEvents,
    audit_tx: Option<ProxyAuditSender>,
    caches: Arc<ProxyCaches>,
    gate: Option<Arc<DataAccessGate>>,
}

impl FromRef<HttpDataProxy> for Arc<dyn DataplaneTransferServiceTrait> {
    fn from_ref(input: &HttpDataProxy) -> Self {
        input.dataplane_service.clone()
    }
}

impl HttpDataProxy {
    /// Builds an HTTP data proxy with strict TLS certificate verification (`false`
    /// invalid-cert acceptance) and private/loopback egress blocked (`false`) by default.
    pub fn new(
        dataplane_service: Arc<dyn DataplaneTransferServiceTrait>,
        repo: Arc<dyn DataplaneRepoTrait>,
    ) -> Self {
        let dns_resolver = Arc::new(SsrfSafeDnsResolver::system());
        let client = Arc::new(ProxyHttpClient::build(false, false, dns_resolver.clone()));
        Self {
            client,
            dns_resolver,
            dataplane_service,
            repo,
            keystore: None,
            oauth_refresher: None,
            accept_invalid_certs: false,
            allow_private_egress: false,
            signals: DataplaneSignalSender::noop(),
            tracker: Arc::new(DeliveryTracker::in_memory()),
            events: DataplaneEvents::new(Arc::new(NoopEventSink)),
            audit_tx: None,
            caches: Arc::new(ProxyCaches::default()),
            gate: None,
        }
    }

    fn rebuild_client(&mut self) {
        self.client = Arc::new(ProxyHttpClient::build(
            self.accept_invalid_certs,
            self.allow_private_egress,
            self.dns_resolver.clone(),
        ));
    }

    /// Attaches the keystore used to resolve vaulted credentials when proxying.
    pub fn with_keystore(mut self, keystore: Arc<dyn KeystoreLookup>) -> Self {
        self.keystore = Some(keystore);
        self
    }

    /// Attaches the live OAuth2 singleflight token refresher for `(Provider, Pull)` transfers.
    pub fn with_oauth_refresher(mut self, refresher: Arc<OAuthTokenRefresher>) -> Self {
        self.oauth_refresher = Some(refresher);
        self
    }

    /// Configures whether self-signed/invalid TLS certificates are accepted upstream
    /// (`false` by default; enable only in controlled local/dev environments).
    pub fn with_accept_invalid_certs(mut self, accept: bool) -> Self {
        self.accept_invalid_certs = accept;
        self.rebuild_client();
        self
    }

    /// Configures whether private, loopback, or link-local egress targets are allowed
    /// (`false` by default; enable only for local/Docker-internal test topologies).
    pub fn with_allow_private_egress(mut self, allow: bool) -> Self {
        self.allow_private_egress = allow;
        self.rebuild_client();
        self
    }

    /// Overrides the anti-SSRF IP-pinning DNS resolver (e.g. deterministic lookup in tests).
    pub fn with_dns_resolver(mut self, resolver: Arc<SsrfSafeDnsResolver>) -> Self {
        self.dns_resolver = resolver;
        self.rebuild_client();
        self
    }

    /// Attaches the control-plane signal sender (`Completed` / `Failed`).
    pub fn with_signals(mut self, signals: DataplaneSignalSender) -> Self {
        self.signals = signals;
        self
    }

    /// Attaches a shared `DeliveryTracker` (e.g. Redis-backed across replicas).
    pub fn with_tracker(mut self, tracker: Arc<DeliveryTracker>) -> Self {
        self.tracker = tracker;
        self
    }

    /// Attaches the canonical event sink for data-access telemetry.
    pub fn with_events(mut self, events: Arc<dyn EventSinkTrait>) -> Self {
        self.events = DataplaneEvents::new(events);
        self
    }

    /// Routes DB transfer audit logs through a non-blocking background batch worker.
    /// Decides every provider-side request against the transfer's agreement.
    pub fn with_gate(mut self, gate: Option<Arc<DataAccessGate>>) -> Self {
        self.gate = gate;
        self
    }

    pub fn with_audit_sender(mut self, audit_tx: ProxyAuditSender) -> Self {
        self.audit_tx = Some(audit_tx);
        self
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(
                dataplane::proxy::BY_DATAPLANE,
                any(Self::forward_request_base),
            )
            .route(dataplane::proxy::PATH, any(Self::forward_request_wildcard))
            .route_layer(Access::transfer_token(Arc::new(self.clone())))
            .with_state(self)
    }

    async fn forward_request_base(
        State(state): State<HttpDataProxy>,
        Path(data_plane_id): Path<String>,
        req: Request,
    ) -> impl IntoResponse {
        Self::handle_request(state, data_plane_id, None, req).await
    }

    async fn forward_request_wildcard(
        State(state): State<HttpDataProxy>,
        Path((data_plane_id, path)): Path<(String, String)>,
        req: Request,
    ) -> impl IntoResponse {
        Self::handle_request(state, data_plane_id, Some(path), req).await
    }

    /// Canonical origin identifier for error envelopes emitted by `role`.
    const fn role_origin(role: &DataplaneRole) -> &'static str {
        match role {
            DataplaneRole::Provider => "provider_dataplane",
            DataplaneRole::Consumer => "consumer_dataplane",
        }
    }

    /// Axum entry point: runs the proxy pipeline and turns an early
    /// `ProxyError` into its typed HTTP error envelope.
    async fn handle_request(
        state: HttpDataProxy,
        data_plane_id: String,
        path: Option<String>,
        req: Request,
    ) -> Response {
        let origin = req
            .extensions()
            .get::<DataplaneTransferDto>()
            .map(|d| Self::role_origin(&d.inner.role))
            .unwrap_or("dataplane");
        match state.proxy(&data_plane_id, path.as_deref(), req).await {
            Ok(response) => response,
            Err(err) => err.envelope(origin).into_http_response(),
        }
    }

    /// Decides the request against the agreement first; a use reserved for it is given back
    /// when the data was not served (an error or a 5xx from the origin).
    async fn proxy(
        &self,
        data_plane_id: &str,
        path: Option<&str>,
        req: Request,
    ) -> Result<Response, ProxyError> {
        // The request body is not Sync: take what the gate needs before awaiting.
        let dataplane = req.extensions().get::<DataplaneTransferDto>().cloned();
        let method = req.method().clone();
        let reservation = self.admit(data_plane_id, path, dataplane, method).await?;
        let result = self.serve(data_plane_id, path, req).await;
        if let (Some(reservation), Some(gate)) = (reservation, &self.gate) {
            let served = matches!(&result, Ok(r) if !r.status().is_server_error());
            if !served {
                gate.refund(reservation).await;
            }
        }
        result
    }

    /// The `dataplane.http.pull` and `dataplane.push.delivery` checkpoints: only the provider
    /// serves under an agreement.
    async fn admit(
        &self,
        data_plane_id: &str,
        path: Option<&str>,
        dataplane: Option<DataplaneTransferDto>,
        method: Method,
    ) -> Result<Option<UseReservation>, ProxyError> {
        let (Some(gate), Some(dataplane)) = (&self.gate, dataplane) else {
            return Ok(None);
        };
        if dataplane.inner.role != DataplaneRole::Provider {
            return Ok(None);
        }
        let tp = parse_urn(&dataplane.inner.transfer_process_id)
            .map_err(|_| ProxyError::NoTransferDoor)?;
        let checkpoint = match dataplane.inner.interaction_mode {
            InteractionMode::Pull => DataAccessGate::HTTP_PULL,
            InteractionMode::Push => DataAccessGate::PUSH_DELIVERY,
        };
        let ttl = Duration::from_secs(
            self.caches
                .get_or_compile_route(&dataplane)
                .delivery_policy
                .policy_cache_ttl_secs,
        );
        match gate.admit_with_ttl(checkpoint, &tp, ttl).await {
            Admission::Admitted(reservation) => Ok(reservation),
            Admission::Denied(denial) => {
                let reason = denial.to_string();
                let err = ProxyError::PolicyDenied(denial);
                self.record_refusal(
                    &dataplane,
                    data_plane_id,
                    path,
                    &method,
                    None,
                    &reason,
                    &err,
                )
                .await;
                Err(err)
            }
            Admission::Exhausted { agreement_id } => {
                gate.forget(&tp);
                self.signals.emit(DataplaneSignal::UsesExhausted {
                    transfer_process_id: tp,
                    agreement_id,
                });
                let err = ProxyError::UsesExhausted;
                self.record_refusal(
                    &dataplane,
                    data_plane_id,
                    path,
                    &method,
                    None,
                    "the agreement has no uses left",
                    &err,
                )
                .await;
                Err(err)
            }
        }
    }

    /// The proxy pipeline, top to bottom: validate transfer state, enforce per-transfer
    /// ingress auth, reserve `FINITE` single-shot quota when applicable, build and validate
    /// target URL (anti-SSRF), resolve credentials, then forward and log.
    async fn serve(
        &self,
        data_plane_id: &str,
        path: Option<&str>,
        req: Request,
    ) -> Result<Response, ProxyError> {
        debug!("* proxy /data/{data_plane_id} (path: {path:?})");

        // The transfer door loaded it: the token in the request is this transfer's.
        let extensions = req.extensions();
        let (Some(Caller::Transfer { transfer_id: urn }), Some(dataplane)) = (
            extensions.get::<Caller>().cloned(),
            extensions.get::<DataplaneTransferDto>().cloned(),
        ) else {
            error!("data proxy route mounted without its transfer door");
            return Err(ProxyError::NoTransferDoor);
        };
        let route = self.caches.get_or_compile_route(&dataplane);
        let req_method = req.method().clone();
        let raw_query = req.uri().query().map(str::to_owned);
        let clean_query = IngressAuthPolicy::strip_token(raw_query.as_deref());

        let policy = route.delivery_policy;
        let is_provider_finite = dataplane.inner.role == DataplaneRole::Provider
            && policy.lifetime == TransferLifetime::Finite;

        if is_provider_finite
            && self.tracker.reserve_finite_slot(&dataplane.inner.id).await
                == ReserveOutcome::Exhausted
        {
            self.events
                .http_data_access(
                    &dataplane,
                    req_method.as_str(),
                    path,
                    Some(410),
                    None,
                    false,
                    Some("finite transfer quota exhausted".to_string()),
                )
                .await;
            self.events
                .policy_decision(
                    &dataplane,
                    PolicyDecisionOutcome::Deny,
                    "finite_delivery_quota",
                    Some("delivery_lifetime_finite"),
                    &[],
                    Some("finite transfer quota exhausted".to_string()),
                )
                .await;
            let err = ProxyError::TransferCompleted;
            self.record_refusal(
                &dataplane,
                data_plane_id,
                path,
                &req_method,
                None,
                "finite transfer quota exhausted",
                &err,
            )
            .await;
            return Err(err);
        }

        let Some((egress, egress_label)) = route.egress.as_ref() else {
            self.emit_failed(
                &dataplane,
                "DATAPLANE_CONFIG_ERROR",
                "invalid or missing egress_config",
            );
            let err = ProxyError::InvalidEgressConfig;
            self.record_refusal(
                &dataplane,
                data_plane_id,
                path,
                &req_method,
                None,
                "invalid or missing egress_config",
                &err,
            )
            .await;
            return Err(err);
        };
        let outbound = match Self::extract_outbound(req).await {
            Ok(outbound) => outbound,
            Err(err) => {
                // Caller payload error: never terminate the transfer, and release any finite slot.
                if is_provider_finite {
                    self.tracker.release_finite_slot(&dataplane.inner.id).await;
                }
                return Err(err);
            }
        };

        let target = match Self::build_target_url(egress, path, clean_query.as_deref()) {
            Ok(target) => target,
            Err(err @ ProxyError::PathTraversal) => {
                if is_provider_finite {
                    self.tracker.release_finite_slot(&dataplane.inner.id).await;
                }
                self.record_refusal(
                    &dataplane,
                    data_plane_id,
                    path,
                    &outbound.method,
                    None,
                    PATH_TRAVERSAL,
                    &err,
                )
                .await;
                return Err(err);
            }
            Err(err) => {
                self.emit_failed(
                    &dataplane,
                    "DATAPLANE_CONFIG_ERROR",
                    "connector egress not handled by HTTP proxy",
                );
                self.record_refusal(
                    &dataplane,
                    data_plane_id,
                    path,
                    &outbound.method,
                    None,
                    "connector egress not handled by HTTP proxy",
                    &err,
                )
                .await;
                return Err(err);
            }
        };
        let safe_target = match self.validate_and_redact_target_url(&target).await {
            Ok(safe_target) => safe_target,
            Err(err) => {
                let safe_target = Self::redact_url(&target);
                let (status_code, reason) = match &err {
                    ProxyError::InvalidTargetUrl => (400, "invalid upstream target URL"),
                    ProxyError::ForbiddenTarget(reason) => (403, *reason),
                    ProxyError::TargetResolutionFailed => {
                        (502, "unable to resolve upstream target host")
                    }
                    _ => (403, "egress target validation failed"),
                };
                self.events
                    .http_data_access(
                        &dataplane,
                        outbound.method.as_str(),
                        path,
                        Some(status_code),
                        None,
                        false,
                        Some(reason.to_string()),
                    )
                    .await;
                self.events
                    .policy_decision(
                        &dataplane,
                        PolicyDecisionOutcome::Deny,
                        "egress_ssrf_guard",
                        Some("egress_target_validation"),
                        &[],
                        Some(reason.to_string()),
                    )
                    .await;
                self.record_refusal(
                    &dataplane,
                    data_plane_id,
                    path,
                    &outbound.method,
                    Some(&safe_target),
                    reason,
                    &err,
                )
                .await;
                match &err {
                    ProxyError::InvalidTargetUrl => {
                        self.emit_failed(
                            &dataplane,
                            "DATAPLANE_INVALID_TARGET_URL",
                            "invalid upstream target URL",
                        );
                    }
                    ProxyError::ForbiddenTarget(reason) => {
                        self.emit_failed(&dataplane, "DATAPLANE_FORBIDDEN_TARGET", *reason);
                    }
                    ProxyError::TargetResolutionFailed => {
                        if self
                            .tracker
                            .record_transient_failure(&dataplane.inner.id, policy.max_retries)
                            .await
                        {
                            self.emit_failed(
                                &dataplane,
                                "DATAPLANE_MAX_RETRIES_EXCEEDED",
                                "unable to resolve upstream target host",
                            );
                        } else if is_provider_finite {
                            self.tracker.release_finite_slot(&dataplane.inner.id).await;
                        }
                    }
                    _ => {}
                }
                return Err(err);
            }
        };
        let credentials = self
            .resolve_credentials_cached(&urn, &dataplane, egress, &route)
            .await;

        Ok(self
            .forward_and_log(
                &urn,
                &dataplane,
                data_plane_id,
                path,
                route.ingress_label,
                egress_label,
                &target,
                safe_target,
                outbound,
                &credentials,
                policy,
                is_provider_finite,
            )
            .await)
    }

    fn emit_completed(&self, dataplane: &DataplaneTransferDto) {
        if let Ok(transfer_process_id) = Urn::from_str(&dataplane.inner.transfer_process_id) {
            self.signals.emit(DataplaneSignal::Completed {
                transfer_process_id,
            });
        }
    }

    fn emit_failed(&self, dataplane: &DataplaneTransferDto, code: &str, reason: impl Into<String>) {
        if let Ok(transfer_process_id) = Urn::from_str(&dataplane.inner.transfer_process_id) {
            self.signals.emit(DataplaneSignal::Failed {
                transfer_process_id,
                code: code.to_string(),
                reason: reason.into(),
            });
        }
    }

    /// Parses the `{data_plane_id}` path segment into a transfer URN.
    fn parse_dataplane_id(raw: &str) -> Result<Urn, DoorFailure> {
        parse_urn(raw).map_err(|_| DoorFailure::Unknown("data_plane_id not urn".into()))
    }

    /// Loads the transfer and enforces that it is `Started` — the proxy only
    /// relays traffic for active transfers.
    async fn load_started_dataplane(&self, urn: &Urn) -> Result<DataplaneTransferDto, DoorFailure> {
        let dataplane = self
            .dataplane_service
            .get_one(&UserInfo::system(), urn)
            .await
            .map_err(|e| match e {
                Errors::MissingResourceError { .. } => {
                    DoorFailure::Unknown("dataplane id not found".into())
                }
                _ => DoorFailure::Unavailable("error fetching dataplane".into()),
            })?;

        if dataplane.inner.state != TransferState::Started {
            return Err(DoorFailure::Scope(format!(
                "Transfer is not STARTED (current: {:?})",
                dataplane.inner.state
            )));
        }
        Ok(dataplane)
    }

    /// Records a token the ingress turned away, as data access, policy decision and transfer event.
    async fn record_ingress_rejection(
        &self,
        dataplane: &DataplaneTransferDto,
        data_plane_id: &str,
        path: Option<&str>,
        method: &Method,
        status: u16,
    ) {
        let reason = "ingress capability rejected";
        self.events
            .http_data_access(
                dataplane,
                method.as_str(),
                path,
                Some(status),
                None,
                false,
                Some(reason.to_string()),
            )
            .await;
        self.events
            .policy_decision(
                dataplane,
                PolicyDecisionOutcome::Deny,
                "ingress_access",
                Some("ingress_capability"),
                &[],
                Some(reason.to_string()),
            )
            .await;
        self.record_rejection_event(
            dataplane,
            data_plane_id,
            path,
            method,
            status,
            None,
            reason,
            None,
        )
        .await;
    }

    /// Extracts method, owned headers, and streaming/size-bounded body without cloning headers.
    async fn extract_outbound(req: Request) -> Result<OutboundRequest, ProxyError> {
        let content_length = req
            .headers()
            .get(CONTENT_LENGTH)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<usize>().ok());
        if let Some(len) = content_length {
            if len > MAX_BODY_BYTES {
                return Err(ProxyError::BodyTooLarge);
            }
        }
        let has_content_length = req.headers().contains_key(CONTENT_LENGTH);
        let has_transfer_encoding = req.headers().contains_key(TRANSFER_ENCODING);
        let (parts, body) = req.into_parts();
        let bodyless = content_length == Some(0)
            || (matches!(
                parts.method,
                Method::GET | Method::HEAD | Method::DELETE | Method::OPTIONS
            ) && !has_content_length
                && !has_transfer_encoding);
        let body_bytes = if bodyless {
            Bytes::new()
        } else {
            to_bytes(body, MAX_BODY_BYTES)
                .await
                .map_err(|_| ProxyError::BodyTooLarge)?
        };
        Ok(OutboundRequest {
            method: parts.method,
            headers: parts.headers,
            body_bytes,
        })
    }

    fn has_path_traversal(raw_path: &str) -> bool {
        if raw_path.contains('\\') || raw_path.contains('\0') {
            return true;
        }
        for segment in raw_path.split('/') {
            if segment == ".." {
                return true;
            }
            if let Ok(decoded) = urlencoding::decode(segment) {
                if decoded == ".."
                    || decoded.contains('\\')
                    || decoded.contains('\0')
                    || decoded.split('/').any(|s| s == "..")
                {
                    return true;
                }
            } else {
                return true;
            }
        }
        false
    }

    /// Builds the upstream URL: egress base path + optional wildcard path (inserted before any
    /// base query string) + merged query parameters, rejecting `..` path traversal segments.
    fn build_target_url(
        egress: &DataplaneProxyEgress,
        path: Option<&str>,
        query: Option<&str>,
    ) -> Result<String, ProxyError> {
        let DataplaneProxyEgress::HttpProxy { path: base, .. } = egress else {
            return Err(ProxyError::UnsupportedEgress);
        };
        if let Some(p) = path {
            if Self::has_path_traversal(p) {
                return Err(ProxyError::PathTraversal);
            }
        }

        let base_no_frag = base.split('#').next().unwrap_or(base);
        let (base_path, base_query) = match base_no_frag.split_once('?') {
            Some((p, q)) => (p, Some(q).filter(|s| !s.is_empty())),
            None => (base_no_frag, None),
        };

        let mut url = base_path.to_string();
        if let Some(p) = path.filter(|s| !s.is_empty()) {
            let trimmed = p.trim_start_matches('/');
            if !trimmed.is_empty() {
                if !url.ends_with('/') {
                    url.push('/');
                }
                url.push_str(trimmed);
            }
        }

        let clean_incoming = query.filter(|s| !s.is_empty());
        match (base_query, clean_incoming) {
            (Some(bq), Some(iq)) => {
                url.push('?');
                url.push_str(bq);
                url.push('&');
                url.push_str(iq);
            }
            (Some(bq), None) => {
                url.push('?');
                url.push_str(bq);
            }
            (None, Some(iq)) => {
                url.push('?');
                url.push_str(iq);
            }
            (None, None) => {}
        }
        Ok(url)
    }

    /// Validates the target URL against SSRF rules (populating the IP-pinning DNS cache)
    /// and returns a redacted representation from the same parse pass.
    async fn validate_and_redact_target_url(&self, target: &str) -> Result<String, ProxyError> {
        let mut parsed = Url::parse(target).map_err(|_| ProxyError::InvalidTargetUrl)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(ProxyError::ForbiddenTarget("unsupported target URL scheme"));
        }
        let Some(host) = parsed.host() else {
            return Err(ProxyError::InvalidTargetUrl);
        };

        if !self.allow_private_egress {
            match host {
                Host::Ipv4(ip) => {
                    if !SsrfSafeDnsResolver::is_global_ipv4(ip) {
                        return Err(ProxyError::ForbiddenTarget(
                            "private, loopback, or reserved target IP blocked",
                        ));
                    }
                }
                Host::Ipv6(ip) => {
                    if !SsrfSafeDnsResolver::is_global_ipv6(ip) {
                        return Err(ProxyError::ForbiddenTarget(
                            "private, loopback, or reserved target IP blocked",
                        ));
                    }
                }
                Host::Domain(domain) => {
                    let lower = domain.trim_end_matches('.').to_ascii_lowercase();
                    if SsrfSafeDnsResolver::is_blocked_hostname(&lower) {
                        return Err(ProxyError::ForbiddenTarget(
                            "local or internal target host blocked",
                        ));
                    }
                    self.dns_resolver
                        .resolve_domain(&lower)
                        .await
                        .map_err(|err| match err {
                            DnsSafetyError::ForbiddenHost(reason) => {
                                ProxyError::ForbiddenTarget(reason)
                            }
                            DnsSafetyError::ForbiddenPrivateIp => ProxyError::ForbiddenTarget(
                                "target host resolves to private, loopback, or reserved IP",
                            ),
                            DnsSafetyError::ResolutionFailed => ProxyError::TargetResolutionFailed,
                        })?;
                }
            }
        }

        if parsed.password().is_none() && parsed.query().is_none() {
            Ok(target.to_string())
        } else {
            Ok(Self::redact_parsed(&mut parsed))
        }
    }

    async fn resolve_credentials_cached(
        &self,
        urn: &Urn,
        dataplane: &DataplaneTransferDto,
        egress: &DataplaneProxyEgress,
        route: &CompiledRoute,
    ) -> ResolvedAuthCredentials {
        if let Some(cached) = self.caches.get_credentials(dataplane) {
            return cached;
        }
        let resolved = self
            .resolve_credentials(urn, dataplane, egress, route.runtime.clone())
            .await;
        self.caches.put_credentials(dataplane, resolved.clone());
        resolved
    }

    /// Determines the credentials to present upstream.
    ///
    /// Only `(Provider, Pull)` forwards to the provider's own backend data source and
    /// therefore uses `flow_control.auth` (resolved via `RuntimeSecretVault`).
    /// All peer-facing or consumer-sink hops (`Consumer + Pull`, `Provider + Push`,
    /// `Consumer + Push`) use the token configured on `egress` (`DataAddress`),
    /// preventing provider backend credentials from ever leaking to a consumer sink.
    async fn resolve_credentials(
        &self,
        urn: &Urn,
        dataplane: &DataplaneTransferDto,
        egress: &DataplaneProxyEgress,
        runtime: Option<DataplaneRuntime>,
    ) -> ResolvedAuthCredentials {
        let uses_connector_auth = dataplane.inner.role == DataplaneRole::Provider
            && dataplane.inner.interaction_mode == InteractionMode::Pull;

        if !uses_connector_auth {
            return Self::egress_credentials(egress);
        }

        // Resolve vaulted placeholders when a keystore is configured.
        let runtime = match (runtime, &self.keystore) {
            (Some(rt), Some(lookup)) => Some(
                RuntimeSecretVault::resolve_with_lookup(rt, lookup, &dataplane.inner.user_id).await,
            ),
            (rt, _) => rt,
        };

        let mut auth = runtime
            .map(|rt| rt.auth)
            .unwrap_or(ResolvedAuthCredentials::NoAuth);

        if OAuthTokenRefresher::needs_proactive_refresh(&auth) {
            if let Some(refresher) = &self.oauth_refresher {
                let stale = match &auth {
                    ResolvedAuthCredentials::OAuth2 { access_token, .. } => {
                        Some(access_token.as_str())
                    }
                    _ => None,
                };
                match refresher.refresh(urn, stale, false).await {
                    Ok(fresh) => {
                        self.caches.invalidate(&dataplane.inner.id);
                        auth = fresh;
                    }
                    Err(e) => {
                        tracing::warn!(
                            dataplane_id = %dataplane.inner.id,
                            error = %e,
                            "Proactive OAuth2 token refresh failed; proceeding with current token"
                        );
                    }
                }
            }
        }

        match auth {
            ResolvedAuthCredentials::NoAuth => Self::egress_credentials(egress),
            other => other,
        }
    }

    fn egress_credentials(egress: &DataplaneProxyEgress) -> ResolvedAuthCredentials {
        match egress {
            DataplaneProxyEgress::HttpProxy {
                token: Some(t),
                token_type,
                ..
            } if !t.is_empty() => match token_type.as_deref() {
                None => ResolvedAuthCredentials::BearerToken { token: t.clone() },
                Some(kind) if kind.eq_ignore_ascii_case("Bearer") => {
                    ResolvedAuthCredentials::BearerToken { token: t.clone() }
                }
                Some(kind) => ResolvedAuthCredentials::OAuth2 {
                    access_token: t.clone(),
                    token_type: kind.to_string(),
                    expires_at: None,
                    refresh_token: None,
                },
            },
            _ => ResolvedAuthCredentials::NoAuth,
        }
    }

    /// Forwards the request upstream, records a transfer event, and maps the
    /// upstream response back to the caller.
    #[allow(clippy::too_many_arguments)]
    async fn forward_and_log(
        &self,
        urn: &Urn,
        dataplane: &DataplaneTransferDto,
        data_plane_id: &str,
        path: Option<&str>,
        ingress_label: &'static str,
        egress_label: &'static str,
        target: &str,
        safe_target: String,
        outbound: OutboundRequest,
        credentials: &ResolvedAuthCredentials,
        policy: DeliveryPolicy,
        is_provider_finite: bool,
    ) -> Response {
        let mut active_creds = credentials.clone();
        let auth_preview = if tracing::enabled!(tracing::Level::DEBUG) {
            Some(Self::preview_auth(&active_creds))
        } else {
            None
        };
        if let Some(preview) = &auth_preview {
            debug!(
                "Proxy {} {} | keystore={} | {}",
                outbound.method,
                safe_target,
                self.keystore.is_some(),
                preview
            );
        }

        // Drop the inbound Authorization header — the proxy injects its own
        // outbound credentials and must never relay its ingress capability token.
        let mut headers = outbound.headers;
        let had_inbound_auth = headers.remove("authorization").is_some();

        let mut obligations = Vec::new();
        if had_inbound_auth {
            obligations.push("ingress_auth_strip");
        }
        if is_provider_finite {
            obligations.push("finite_quota_consume");
        }
        self.emit_telemetry_envelope(DataplaneEvents::build_policy_decision_envelope(
            dataplane,
            PolicyDecisionOutcome::Permit,
            "data_transfer",
            if is_provider_finite {
                Some("delivery_lifetime_finite")
            } else {
                Some("ingress_capability")
            },
            &obligations,
            None,
        ))
        .await;
        if had_inbound_auth {
            self.emit_telemetry_envelope(DataplaneEvents::build_obligation_executed_envelope(
                dataplane,
                "ingress_auth_strip",
                "header_sanitization",
                true,
                None,
                Some("stripped inbound Authorization header before upstream forward".to_string()),
                None,
            ))
            .await;
        }

        let started = Instant::now();
        let method = outbound.method;
        let body_bytes = outbound.body_bytes;
        let retry_headers = headers.clone();
        let mut response = self
            .client
            .forward(
                method.clone(),
                target,
                headers,
                StreamBody::from(body_bytes.clone()),
                &active_creds,
            )
            .await;

        let can_refresh_on_401 = dataplane.inner.role == DataplaneRole::Provider
            && dataplane.inner.interaction_mode == InteractionMode::Pull
            && matches!(
                &response,
                Ok(up) if up.response.status() == StatusCode::UNAUTHORIZED
            );
        if can_refresh_on_401 {
            if let (
                Some(refresher),
                ResolvedAuthCredentials::OAuth2 {
                    access_token: stale,
                    ..
                },
            ) = (&self.oauth_refresher, &active_creds)
            {
                if let Ok(fresh) = refresher.refresh(urn, Some(stale.as_str()), true).await {
                    self.caches.invalidate(&dataplane.inner.id);
                    self.caches.put_credentials(dataplane, fresh.clone());
                    active_creds = fresh;
                    response = self
                        .client
                        .forward(
                            method.clone(),
                            target,
                            retry_headers,
                            StreamBody::from(body_bytes),
                            &active_creds,
                        )
                        .await;
                }
            }
        }

        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);

        let auth_preview = auth_preview.unwrap_or_else(|| {
            if matches!(
                &response,
                Ok(r) if r.response.status().is_client_error() || r.response.status().is_server_error()
            ) {
                Self::preview_auth(&active_creds)
            } else {
                String::new()
            }
        });
        self.evaluate_and_map_response(
            dataplane,
            data_plane_id,
            path,
            ingress_label,
            egress_label,
            policy,
            is_provider_finite,
            response,
            &method,
            &safe_target,
            &auth_preview,
            duration_ms,
        )
        .await
    }

    async fn emit_telemetry_envelope(&self, envelope: Option<events::EventEnvelope>) {
        let Some(envelope) = envelope else {
            return;
        };
        if let Some(audit_tx) = &self.audit_tx {
            audit_tx.try_send_envelope(envelope);
            return;
        }
        self.events.emit_envelope(envelope).await;
    }

    /// Persists a best-effort transfer event describing this proxied request (or structured rejection).
    #[allow(clippy::too_many_arguments)]
    async fn record_event(
        &self,
        dataplane: &DataplaneTransferDto,
        data_plane_id: &str,
        path: Option<&str>,
        ingress_type: &'static str,
        egress_type: &'static str,
        safe_target: &str,
        method: &Method,
        status: u16,
        envelope: Option<&DataplaneErrorEnvelope>,
        transport_failure: Option<&str>,
        duration_ms: u64,
    ) {
        let role = &dataplane.inner.role;
        let mode = &dataplane.inner.interaction_mode;
        let allowed = (200..400).contains(&status) && envelope.is_none();
        let denial_reason = envelope
            .map(DataplaneErrorEnvelope::summary_reason)
            .or_else(|| transport_failure.map(ToString::to_string))
            .or_else(|| (!allowed && status != 0).then(|| format!("upstream HTTP {status}")));

        self.emit_telemetry_envelope(DataplaneEvents::build_http_data_access_envelope(
            dataplane,
            method.as_str(),
            path,
            (status != 0).then_some(status),
            Some(duration_ms),
            allowed,
            denial_reason.clone(),
        ))
        .await;

        let (level, message, data) = match envelope {
            None => (
                LogLevel::Info,
                format!(
                    "Transfer [{role}|{mode}] from {data_plane_id} to {safe_target} | Ingress: {ingress_type} | Egress: {egress_type}"
                ),
                json!({
                    "role": role,
                    "mode": mode,
                    "ingress": ingress_type,
                    "egress": egress_type,
                    "origin_path": path,
                    "method": method.as_str(),
                    "target": safe_target,
                    "status": status,
                }),
            ),
            Some(env) => {
                let lvl = if status == 0 || env.status >= 500 {
                    LogLevel::Error
                } else {
                    LogLevel::Warn
                };
                let reason = env.summary_reason();
                (
                    lvl,
                    format!(
                        "Rejected [{role}|{mode}] from {data_plane_id} to {safe_target}: {reason}"
                    ),
                    json!({
                        "role": role,
                        "mode": mode,
                        "ingress": ingress_type,
                        "egress": egress_type,
                        "origin_path": path,
                        "method": method.as_str(),
                        "target": safe_target,
                        "status": status,
                        "code": env.error,
                        "category": env.category,
                        "origin": env.origin,
                        "reason": reason,
                        "detail": env.detail,
                        "retryable": env.retryable,
                    }),
                )
            }
        };

        let event = NewTransferEvent {
            owner: dataplane.inner.owner(),
            transfer_id: dataplane.inner.id.clone(),
            level,
            component: "DataProxy".to_string(),
            message,
            data: Some(data),
        };

        // Fire-and-forget: queue when background batch worker is active; sync in unit tests.
        self.persist_transfer_event(event, "transfer").await;
    }

    /// Records the refusal `err` of a request before forwarding it, with the code, category and
    /// retryability its caller is answered.
    #[allow(clippy::too_many_arguments)]
    async fn record_refusal(
        &self,
        dataplane: &DataplaneTransferDto,
        data_plane_id: &str,
        path: Option<&str>,
        method: &Method,
        safe_target: Option<&str>,
        reason: &str,
        err: &ProxyError,
    ) {
        let envelope = err.envelope(Self::role_origin(&dataplane.inner.role));
        self.record_rejection_event(
            dataplane,
            data_plane_id,
            path,
            method,
            envelope.status,
            safe_target,
            reason,
            Some(&envelope),
        )
        .await;
    }

    /// Persists a best-effort warning event when a request is rejected before forwarding; without
    /// an `envelope` when the door rejected it, as it answers in plain text.
    #[allow(clippy::too_many_arguments)]
    async fn record_rejection_event(
        &self,
        dataplane: &DataplaneTransferDto,
        data_plane_id: &str,
        path: Option<&str>,
        method: &Method,
        status: u16,
        safe_target: Option<&str>,
        reason: &str,
        envelope: Option<&DataplaneErrorEnvelope>,
    ) {
        let role = dataplane.inner.role.clone();
        let mode = dataplane.inner.interaction_mode.clone();
        let message = match safe_target {
            Some(target) => {
                format!("Rejected [{role}|{mode}] from {data_plane_id} to {target}: {reason}")
            }
            None => format!("Rejected [{role}|{mode}] for {data_plane_id}: {reason}"),
        };
        let mut data = json!({
            "role": role,
            "mode": mode,
            "origin_path": path,
            "method": method.to_string(),
            "target": safe_target,
            "status": status,
            "reason": reason,
        });
        if let Some(envelope) = envelope {
            data["code"] = json!(envelope.error);
            data["category"] = json!(envelope.category);
            data["origin"] = json!(envelope.origin);
            data["retryable"] = json!(envelope.retryable);
        }
        let event = NewTransferEvent {
            owner: dataplane.inner.owner(),
            transfer_id: dataplane.inner.id.clone(),
            level: LogLevel::Warn,
            component: "DataProxy".to_string(),
            message,
            data: Some(data),
        };

        self.persist_transfer_event(event, "rejection transfer")
            .await;
    }

    async fn persist_transfer_event(&self, event: NewTransferEvent, label: &'static str) {
        if let Some(audit_tx) = &self.audit_tx {
            audit_tx.try_send(event);
            return;
        }
        if let Err(e) = self
            .repo
            .get_transfer_events_repo()
            .create_transfer_event(&event)
            .await
        {
            error!("Failed to log {label} event: {e:?}");
        }
    }

    async fn read_bounded_error_body(res: ymir_client::Response) -> String {
        let mut buf = Vec::new();
        let mut stream = res.bytes_stream();
        let mut truncated = false;
        while let Some(chunk) = stream.next().await {
            let Ok(bytes) = chunk else {
                if buf.is_empty() {
                    return "<unreadable>".to_string();
                }
                break;
            };
            let remaining = MAX_ERROR_BODY_BYTES.saturating_sub(buf.len());
            if bytes.len() > remaining {
                buf.extend_from_slice(&bytes[..remaining]);
                truncated = true;
                break;
            }
            buf.extend_from_slice(&bytes);
        }
        let mut text = String::from_utf8_lossy(&buf).into_owned();
        if truncated {
            text.push_str("... [truncated]");
        }
        text
    }

    /// Evaluates control-plane signaling (`Completed` / `Failed` with `maxRetries`), records the
    /// transfer event, and maps upstream errors across private-origin vs dataspace-peer boundaries.
    #[allow(clippy::too_many_arguments)]
    async fn evaluate_and_map_response(
        &self,
        dataplane: &DataplaneTransferDto,
        data_plane_id: &str,
        path: Option<&str>,
        ingress_label: &'static str,
        egress_label: &'static str,
        policy: DeliveryPolicy,
        is_provider_finite: bool,
        result: Outcome<ProxyUpstreamResponse>,
        method: &Method,
        safe_target: &str,
        auth_preview: &str,
        duration_ms: u64,
    ) -> Response {
        let dp_id = &dataplane.inner.id;
        let role = &dataplane.inner.role;
        let mode = &dataplane.inner.interaction_mode;
        let keystore_present = self.keystore.is_some();

        match result {
            Ok(up) if up.response.status().is_client_error() => {
                let ProxyUpstreamResponse {
                    response: res,
                    permits: _permits,
                } = up;
                let status = res.status();
                let has_marker = res.headers().contains_key(DATAPLANE_ERROR_HEADER);
                let body_text = Self::read_bounded_error_body(res).await;
                error!(
                    "Upstream {} {} -> {} | sent=[{}] keystore={}",
                    method, safe_target, status, auth_preview, keystore_present
                );
                let envelope =
                    Self::build_upstream_error_envelope(role, mode, status, has_marker, &body_text);
                self.classify_upstream_client_error(dataplane, policy, is_provider_finite, status)
                    .await;
                self.record_event(
                    dataplane,
                    data_plane_id,
                    path,
                    ingress_label,
                    egress_label,
                    safe_target,
                    method,
                    envelope.status,
                    Some(&envelope),
                    None,
                    duration_ms,
                )
                .await;
                envelope.into_http_response()
            }
            Ok(up) if up.response.status().is_server_error() => {
                let ProxyUpstreamResponse {
                    response: res,
                    permits: _permits,
                } = up;
                let status = res.status();
                let has_marker = res.headers().contains_key(DATAPLANE_ERROR_HEADER);
                let body_text = Self::read_bounded_error_body(res).await;
                error!(
                    "Upstream {} {} -> {} | sent=[{}] keystore={}",
                    method, safe_target, status, auth_preview, keystore_present
                );
                let envelope =
                    Self::build_upstream_error_envelope(role, mode, status, has_marker, &body_text);
                let should_count_retry = !matches!(
                    (role, mode),
                    (DataplaneRole::Consumer, InteractionMode::Pull) if !envelope.retryable
                );
                if should_count_retry
                    && self
                        .tracker
                        .record_transient_failure(dp_id, policy.max_retries)
                        .await
                {
                    self.emit_failed(
                        dataplane,
                        "DATAPLANE_MAX_RETRIES_EXCEEDED",
                        format!("upstream returned {status} ({})", envelope.error),
                    );
                } else if is_provider_finite {
                    self.tracker.release_finite_slot(dp_id).await;
                }
                self.record_event(
                    dataplane,
                    data_plane_id,
                    path,
                    ingress_label,
                    egress_label,
                    safe_target,
                    method,
                    envelope.status,
                    Some(&envelope),
                    None,
                    duration_ms,
                )
                .await;
                envelope.into_http_response()
            }
            Ok(up) => {
                self.record_event(
                    dataplane,
                    data_plane_id,
                    path,
                    ingress_label,
                    egress_label,
                    safe_target,
                    method,
                    up.response.status().as_u16(),
                    None,
                    None,
                    duration_ms,
                )
                .await;
                if is_provider_finite {
                    match (role, mode) {
                        (DataplaneRole::Provider, InteractionMode::Pull) => {
                            // Keep transient-failure count intact until the finite body reaches EOF.
                            return self.relay_finite_pull_response(dataplane, policy, up);
                        }
                        (DataplaneRole::Provider, InteractionMode::Push) => {
                            self.tracker.record_success(dp_id).await;
                            if self.tracker.complete_finite_slot(dp_id).await {
                                self.events
                                    .obligation_executed(
                                        dataplane,
                                        "finite_quota_consume",
                                        "finite_delivery_quota",
                                        true,
                                        None,
                                        Some("finite push delivery quota consumed".to_string()),
                                        None,
                                    )
                                    .await;
                                self.emit_completed(dataplane);
                            }
                        }
                        _ => {
                            self.tracker.record_success(dp_id).await;
                        }
                    }
                } else {
                    self.tracker.record_success(dp_id).await;
                }
                Self::relay_response(up)
            }
            Err(e) => {
                error!("Proxy forward failed {} {}: {:?}", method, safe_target, e);
                if self
                    .tracker
                    .record_transient_failure(dp_id, policy.max_retries)
                    .await
                {
                    self.emit_failed(
                        dataplane,
                        "DATAPLANE_MAX_RETRIES_EXCEEDED",
                        format!("upstream connection failed: {e}"),
                    );
                } else if is_provider_finite {
                    self.tracker.release_finite_slot(dp_id).await;
                }
                let envelope = match (role, mode) {
                    (DataplaneRole::Consumer, InteractionMode::Pull) => {
                        DataplaneErrorEnvelope::new(
                            StatusCode::BAD_GATEWAY,
                            "PROVIDER_DATAPLANE_UNREACHABLE",
                            DataplaneErrorCategory::Peer,
                            "consumer_dataplane",
                            "Could not reach provider dataplane endpoint.",
                            true,
                        )
                    }
                    (DataplaneRole::Provider, InteractionMode::Pull) => {
                        DataplaneErrorEnvelope::new(
                            StatusCode::BAD_GATEWAY,
                            "PROVIDER_ORIGIN_UNAVAILABLE",
                            DataplaneErrorCategory::Origin,
                            "provider_dataplane",
                            "Provider data source is temporarily unavailable.",
                            true,
                        )
                    }
                    (_, InteractionMode::Push) => DataplaneErrorEnvelope::new(
                        StatusCode::BAD_GATEWAY,
                        "PUSH_SINK_UNREACHABLE",
                        DataplaneErrorCategory::Peer,
                        Self::role_origin(role),
                        "Could not reach push sink endpoint.",
                        true,
                    ),
                };
                let err_reason = e.reason();
                self.record_event(
                    dataplane,
                    data_plane_id,
                    path,
                    ingress_label,
                    egress_label,
                    safe_target,
                    method,
                    0,
                    Some(&envelope),
                    Some(err_reason),
                    duration_ms,
                )
                .await;
                envelope.into_http_response()
            }
        }
    }

    /// Maps an upstream HTTP 4xx/5xx into a sanitized [`DataplaneErrorEnvelope`] on the provider
    /// origin boundary, or preserves a canonical peer envelope on the consumer dataspace boundary.
    fn build_upstream_error_envelope(
        role: &DataplaneRole,
        mode: &InteractionMode,
        status: StatusCode,
        has_marker: bool,
        body_text: &str,
    ) -> DataplaneErrorEnvelope {
        match (role, mode) {
            (DataplaneRole::Consumer, InteractionMode::Pull) => {
                if let Some(peer_env) =
                    DataplaneErrorEnvelope::from_peer_body(status, has_marker, body_text)
                {
                    return peer_env.with_via("consumer_dataplane");
                }
                let retryable = status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS;
                let msg = if status.is_server_error() {
                    format!(
                        "Peer dataplane returned an error (HTTP {}).",
                        status.as_u16()
                    )
                } else {
                    format!(
                        "Peer dataplane rejected the request (HTTP {}).",
                        status.as_u16()
                    )
                };
                DataplaneErrorEnvelope::new(
                    status,
                    "PEER_DATAPLANE_ERROR",
                    DataplaneErrorCategory::Peer,
                    "provider_dataplane",
                    msg,
                    retryable,
                )
                .with_via("consumer_dataplane")
            }
            (DataplaneRole::Provider, InteractionMode::Pull) => {
                // Internal backend 401/403 is a provider-side credential misconfiguration, not a
                // failure of the consumer's DSP capability token: translate to 502 Bad Gateway.
                if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                    DataplaneErrorEnvelope::new(
                        StatusCode::BAD_GATEWAY,
                        "PROVIDER_ORIGIN_AUTH_ERROR",
                        DataplaneErrorCategory::Origin,
                        "provider_dataplane",
                        "Provider could not authenticate to its upstream data source.",
                        false,
                    )
                } else if status.is_client_error() {
                    DataplaneErrorEnvelope::new(
                        status,
                        "PROVIDER_ORIGIN_REJECTED",
                        DataplaneErrorCategory::Origin,
                        "provider_dataplane",
                        format!(
                            "Provider data source rejected the request (HTTP {}).",
                            status.as_u16()
                        ),
                        status == StatusCode::TOO_MANY_REQUESTS,
                    )
                } else {
                    DataplaneErrorEnvelope::new(
                        status,
                        "PROVIDER_ORIGIN_UNAVAILABLE",
                        DataplaneErrorCategory::Origin,
                        "provider_dataplane",
                        "Provider data source is temporarily unavailable.",
                        true,
                    )
                }
            }
            (_, InteractionMode::Push) => {
                if status.is_client_error() {
                    DataplaneErrorEnvelope::new(
                        status,
                        "PUSH_SINK_REJECTED",
                        DataplaneErrorCategory::Peer,
                        Self::role_origin(role),
                        format!("Push sink rejected delivery (HTTP {}).", status.as_u16()),
                        status == StatusCode::TOO_MANY_REQUESTS,
                    )
                } else {
                    DataplaneErrorEnvelope::new(
                        status,
                        "PUSH_SINK_UNAVAILABLE",
                        DataplaneErrorCategory::Peer,
                        Self::role_origin(role),
                        "Push sink is temporarily unavailable.",
                        true,
                    )
                }
            }
        }
    }

    async fn classify_upstream_client_error(
        &self,
        dataplane: &DataplaneTransferDto,
        policy: DeliveryPolicy,
        is_provider_finite: bool,
        status: StatusCode,
    ) {
        let dp_id = &dataplane.inner.id;
        let role = &dataplane.inner.role;
        let mode = &dataplane.inner.interaction_mode;

        match (role, mode) {
            (DataplaneRole::Provider, InteractionMode::Pull) => {
                if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
                    self.emit_failed(
                        dataplane,
                        "DATAPLANE_UPSTREAM_AUTH_REJECTED",
                        format!("backend rejected connector credentials ({status})"),
                    );
                } else if is_provider_finite {
                    if self
                        .tracker
                        .record_transient_failure(dp_id, policy.max_retries)
                        .await
                    {
                        self.emit_failed(
                            dataplane,
                            "DATAPLANE_FINITE_RESOURCE_ERROR",
                            format!("finite pull upstream returned {status}"),
                        );
                    } else {
                        self.tracker.release_finite_slot(dp_id).await;
                    }
                }
            }
            (DataplaneRole::Provider, InteractionMode::Push)
            | (DataplaneRole::Consumer, InteractionMode::Push) => {
                if matches!(
                    status,
                    StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::GONE
                ) {
                    self.emit_failed(
                        dataplane,
                        "DATAPLANE_SINK_REJECTED",
                        format!("push sink permanently rejected delivery ({status})"),
                    );
                } else if is_provider_finite {
                    if self
                        .tracker
                        .record_transient_failure(dp_id, policy.max_retries)
                        .await
                    {
                        self.emit_failed(
                            dataplane,
                            "DATAPLANE_FINITE_PUSH_REJECTED",
                            format!("finite push sink returned {status}"),
                        );
                    } else {
                        self.tracker.release_finite_slot(dp_id).await;
                    }
                }
            }
            (DataplaneRole::Consumer, InteractionMode::Pull) => {
                if status == StatusCode::UNAUTHORIZED {
                    self.emit_failed(
                        dataplane,
                        "DATAPLANE_PEER_AUTH_REJECTED",
                        "provider proxy rejected consumer capability token (401 Unauthorized)",
                    );
                }
            }
        }
    }

    /// Streams the upstream response back to the client while arming `SignalOnEofStream`
    /// so `DataplaneSignal::Completed` fires once the payload reaches clean `EOF`.
    fn relay_finite_pull_response(
        &self,
        dataplane: &DataplaneTransferDto,
        policy: DeliveryPolicy,
        upstream: ProxyUpstreamResponse,
    ) -> Response {
        let ProxyUpstreamResponse { response, permits } = upstream;
        let status = response.status();
        let headers = response.headers().clone();
        let expected_bytes = if status == StatusCode::NO_CONTENT {
            Some(0)
        } else {
            headers
                .get(axum::http::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
        };
        let permit_stream = PermitBoundStream {
            inner: Box::pin(response.bytes_stream()),
            _permits: permits,
        };
        let mut wrapped = SignalOnEofStream {
            inner: Box::pin(permit_stream),
            dataplane_id: dataplane.inner.id.clone(),
            transfer_process_id: Urn::from_str(&dataplane.inner.transfer_process_id).ok(),
            max_retries: policy.max_retries,
            expected_bytes,
            delivered_bytes: 0,
            tracker: self.tracker.clone(),
            signals: self.signals.clone(),
            finished: false,
        };
        if expected_bytes == Some(0) {
            wrapped.complete_once();
        }
        let body = Body::from_stream(wrapped);

        let mut response = Response::builder().status(status);
        if let Some(out_headers) = response.headers_mut() {
            Self::copy_response_headers(&headers, out_headers);
        }
        response
            .body(body)
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }

    /// Streams the upstream response back to the client, dropping hop-by-hop
    /// headers that must not be relayed end-to-end (RFC 7230 §6.1).
    fn relay_response(upstream: ProxyUpstreamResponse) -> Response {
        let ProxyUpstreamResponse { response, permits } = upstream;
        let status = response.status();
        let headers = response.headers().clone();
        let body = Body::from_stream(PermitBoundStream {
            inner: Box::pin(response.bytes_stream()),
            _permits: permits,
        });

        let mut response = Response::builder().status(status);
        if let Some(out_headers) = response.headers_mut() {
            Self::copy_response_headers(&headers, out_headers);
        }
        response
            .body(body)
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }

    fn copy_response_headers(src: &HeaderMap, dst: &mut HeaderMap) {
        for (key, value) in src.iter() {
            if HOP_BY_HOP_HEADERS
                .iter()
                .any(|h| key.as_str().eq_ignore_ascii_case(h))
            {
                continue;
            }
            dst.append(key.clone(), value.clone());
        }
    }

    /// Human-readable label of the configured egress kind.
    fn egress_label(egress: &DataplaneProxyEgress) -> &'static str {
        match egress {
            DataplaneProxyEgress::HttpProxy { .. } => "HttpProxy",
            _ => "Unknown",
        }
    }

    /// Renders a fully redacted, log-safe description of the outbound credentials.
    fn preview_auth(credentials: &ResolvedAuthCredentials) -> String {
        match credentials {
            ResolvedAuthCredentials::NoAuth => "Authorization: <none>".to_string(),
            ResolvedAuthCredentials::BearerToken { .. } => {
                "Authorization: Bearer [REDACTED]".to_string()
            }
            ResolvedAuthCredentials::ApiKey { key, location, .. } => {
                format!("ApiKey({location:?}:{key}=[REDACTED])")
            }
            ResolvedAuthCredentials::BasicAuth { username, .. } => {
                format!("Authorization: Basic <{username}:[REDACTED]>")
            }
            ResolvedAuthCredentials::OAuth2 { token_type, .. } => {
                format!("Authorization: {token_type} [REDACTED]")
            }
        }
    }

    fn is_sensitive_key(key: &str) -> bool {
        let lower = key.to_ascii_lowercase();
        lower.contains("token")
            || lower.contains("key")
            || lower.contains("secret")
            || lower.contains("password")
            || lower.contains("auth")
            || lower.contains("sig")
            || lower.contains("credential")
    }

    fn redact_parsed(parsed: &mut Url) -> String {
        if parsed.password().is_some() {
            let _ = parsed.set_password(Some("[REDACTED]"));
        }
        if parsed.query().is_some()
            && parsed
                .query_pairs()
                .any(|(k, _)| Self::is_sensitive_key(&k))
        {
            let redacted: Vec<(String, String)> = parsed
                .query_pairs()
                .map(|(k, v)| {
                    if Self::is_sensitive_key(&k) {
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

    /// Redacts sensitive query-string values (`token`, `key`, `secret`, `password`,
    /// `auth`, `sig`, `credential`) before writing a URL to logs or transfer events.
    pub fn redact_url(raw: &str) -> String {
        let Ok(mut parsed) = Url::parse(raw) else {
            return "<invalid-url>".to_string();
        };
        Self::redact_parsed(&mut parsed)
    }
}

#[async_trait::async_trait]
impl TransferTokenVerifierTrait for HttpDataProxy {
    /// The started transfer the path names, if the request carries its token; leaves it loaded.
    async fn verify(&self, parts: &mut Parts) -> Result<Urn, DoorFailure> {
        let params = RawPathParams::from_request_parts(parts, &())
            .await
            .map_err(|e| DoorFailure::Unknown(e.to_string()))?;
        let data_plane_id = params
            .iter()
            .find(|(key, _)| *key == "data_plane_id")
            .map(|(_, value)| value.to_string())
            .ok_or_else(|| DoorFailure::Unknown("no data_plane_id in the path".into()))?;
        let path = params
            .iter()
            .find(|(key, _)| *key == "path")
            .map(|(_, value)| value.to_string());
        let urn = Self::parse_dataplane_id(&data_plane_id)?;
        let dataplane = self.load_started_dataplane(&urn).await?;
        let route = self.caches.get_or_compile_route(&dataplane);
        if let Err(failure) = route.ingress_auth.check(&parts.headers, parts.uri.query()) {
            let status = failure.status(EntryKind::DataPlane).as_u16();
            self.record_ingress_rejection(
                &dataplane,
                &data_plane_id,
                path.as_deref(),
                &parts.method,
                status,
            )
            .await;
            return Err(failure);
        }
        parts.extensions.insert(dataplane);
        Ok(urn)
    }
}
