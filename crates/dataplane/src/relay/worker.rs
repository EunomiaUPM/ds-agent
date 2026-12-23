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

//! Per-transfer supervised `KafkaRelayWorker`: streams records to an SSRF-validated HTTP sink
//! with manual offset commits, lease heartbeats during slow deliveries, and cross-replica stop checks.

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use base64::{engine::general_purpose::STANDARD, Engine};
use connector::TransferLifetime;
use dataplane_api::entities::DataplaneSignal;
use events::EventSinkTrait;
use hyper::Method;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};
use urn::Urn;
use ymir_client::{DnsSafetyError, SsrfSafeClient};
use ymir_core::errors::Errors;
use ymir_core::types::access::UserInfo;
use ymir_oauth::Owner;

use crate::data::factory_trait::DataplaneRepoTrait;
use crate::data::sea_orm::orm::transfer_event::{LogLevel, NewTransferEvent};
use crate::engine::dataplane_drivers::proxy::http::HttpProxyDriver;
use crate::engine::dataplane_manager::dataplane_proxy::DataplaneProxyEgress;
use crate::engine::dataplane_manager::dataplane_runtime::{
    DeliveryPolicy, ResolvedAuthCredentials,
};
use crate::entities::dataplane_transfers::TransferState;
use crate::proxy::{
    Admission, DataAccessGate, DeliveryTracker, HttpDataProxy, ProxyAuditSender, UseReservation,
};
use crate::relay::consumer::{KafkaConsumerConfig, KafkaConsumerSession, KafkaRecord};
use crate::relay::lease::{KafkaLeaseManager, LeaseRenewOutcome};
use crate::services::dataplane_transfers::DataplaneTransferServiceTrait;
use crate::setup::DataplaneEvents;
use crate::signals::DataplaneSignalSender;

/// Default exponential backoff schedule (ms) applied between transient sink failures.
pub const DEFAULT_KAFKA_RELAY_BACKOFF_MS: &[u64] = &[250, 500, 1000, 2000, 4000];
/// Default cross-replica state check cadence (`5 s`).
pub const DEFAULT_KAFKA_STATE_CHECK_INTERVAL: Duration = Duration::from_secs(5);

const RELAY_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_CONSECUTIVE_LEASE_ERRORS: u32 = 2;

/// Complete per-transfer parameters needed to launch a `KafkaRelayWorker`.
#[derive(Clone, Debug)]
pub struct KafkaRelayTaskSpec {
    pub dataplane_id: String,
    pub transfer_process_id: Urn,
    pub owner: Owner,
    pub consumer_config: KafkaConsumerConfig,
    pub egress: DataplaneProxyEgress,
    pub delivery_policy: DeliveryPolicy,
}

enum SinkTargetError {
    InvalidUrl,
    Forbidden(&'static str),
    ResolutionFailed,
}

enum DeliveryOutcome {
    Delivered(u16),
    PermanentFailure { status: u16, reason: String },
    TransientFailure { status: Option<u16>, reason: String },
}

struct RelayHeartbeats {
    lease_ticker: tokio::time::Interval,
    state_ticker: tokio::time::Interval,
    consecutive_lease_errors: u32,
    should_release_lease: bool,
}

/// Active per-transfer streaming loop (`Kafka -> HTTP sink`).
pub struct KafkaRelayWorker {
    pub spec: KafkaRelayTaskSpec,
    pub owner_token: String,
    pub session: Box<dyn KafkaConsumerSession>,
    pub client: Arc<SsrfSafeClient>,
    pub lease: Arc<KafkaLeaseManager>,
    pub transfer_svc: Option<Arc<dyn DataplaneTransferServiceTrait>>,
    pub audit_tx: Option<ProxyAuditSender>,
    pub repo: Option<Arc<dyn DataplaneRepoTrait>>,
    pub tracker: Arc<DeliveryTracker>,
    /// The PEP of data access; none when composed without policies.
    pub gate: Option<Arc<DataAccessGate>>,
    pub signals: DataplaneSignalSender,
    pub events: Arc<dyn EventSinkTrait>,
    pub allow_private_egress: bool,
    pub backoff_ms: Vec<u64>,
    pub state_check_interval: Duration,
}

impl KafkaRelayWorker {
    pub fn build_http_client(
        accept_invalid_certs: bool,
        allow_private_egress: bool,
    ) -> SsrfSafeClient {
        SsrfSafeClient::new(
            allow_private_egress,
            accept_invalid_certs,
            RELAY_REQUEST_TIMEOUT,
        )
    }

    /// Runs the relay loop until cancelled, stopped cross-replica, lease-lost, completed (`FINITE`),
    /// or failed permanently.
    pub async fn run(mut self, cancel: CancellationToken) {
        let dp_id = self.spec.dataplane_id.clone();
        let (sink_url, sink_credentials) = match Self::extract_sink(&self.spec.egress) {
            Ok(pair) => pair,
            Err(reason) => {
                self.emit_failed("DATAPLANE_CONFIG_ERROR", reason).await;
                self.lease.release_for(&dp_id, &self.owner_token).await;
                return;
            }
        };

        let renew_every = self.lease.renew_interval();
        let mut lease_ticker = tokio::time::interval(renew_every);
        lease_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        lease_ticker.tick().await;

        let state_every = self
            .state_check_interval
            .min(renew_every)
            .max(Duration::from_millis(20));
        let mut state_ticker = tokio::time::interval(state_every);
        state_ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        state_ticker.tick().await;

        let mut hb = RelayHeartbeats {
            lease_ticker,
            state_ticker,
            consecutive_lease_errors: 0,
            should_release_lease: true,
        };
        let mut pending_sync_commit: Option<(String, i32, i64)> = None;

        info!(
            dataplane_id = %dp_id,
            topic = %self.spec.consumer_config.topic,
            group_id = %self.spec.consumer_config.group_id,
            "KafkaRelayWorker started"
        );

        loop {
            let record = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    debug!(dataplane_id = %dp_id, "KafkaRelayWorker cancelled cleanly");
                    break;
                }
                _ = hb.lease_ticker.tick() => {
                    if !self.renew_lease_or_stop(&mut hb).await {
                        break;
                    }
                    continue;
                }
                _ = hb.state_ticker.tick() => {
                    if !self.is_still_started().await {
                        break;
                    }
                    continue;
                }
                rec = self.session.recv() => match rec {
                    Ok(r) => r,
                    Err(err) => {
                        let exceeded = self
                            .tracker
                            .record_transient_failure(&dp_id, self.spec.delivery_policy.max_retries)
                            .await;
                        warn!(
                            dataplane_id = %dp_id,
                            error = %err,
                            exceeded,
                            "Kafka consumer recv error"
                        );
                        if exceeded {
                            self.emit_failed(
                                "DATAPLANE_KAFKA_CONSUMER_ERROR",
                                format!("Kafka consumer error exceeded maxRetries: {err}"),
                            )
                            .await;
                            break;
                        }
                        if self.backoff_with_heartbeats(&cancel, &mut hb, 0).await {
                            break;
                        }
                        continue;
                    }
                }
            };

            let Ok(reservation) = self.admit(&cancel, &mut hb).await else {
                break;
            };
            if !self
                .deliver_with_retries(&record, &sink_url, &sink_credentials, &cancel, &mut hb)
                .await
            {
                if let (Some(gate), Some(reservation)) = (&self.gate, reservation) {
                    gate.refund(reservation).await;
                }
                break;
            }

            let is_finite = self.spec.delivery_policy.lifetime == TransferLifetime::Finite;
            if let Err(err) = self
                .session
                .commit(&record.topic, record.partition, record.offset, is_finite)
                .await
            {
                warn!(
                    dataplane_id = %dp_id,
                    topic = %record.topic,
                    partition = record.partition,
                    offset = record.offset,
                    error = %err,
                    "Failed to commit Kafka offset after 2xx sink delivery"
                );
            } else if is_finite {
                pending_sync_commit = None;
            } else {
                pending_sync_commit = Some((record.topic.clone(), record.partition, record.offset));
            }

            if is_finite {
                if self.tracker.complete_finite_slot(&dp_id).await {
                    info!(
                        dataplane_id = %dp_id,
                        transfer_process_id = %self.spec.transfer_process_id,
                        "FINITE Kafka relay delivered record; signaling Completed"
                    );
                    self.signals.emit(DataplaneSignal::Completed {
                        transfer_process_id: self.spec.transfer_process_id.clone(),
                    });
                }
                break;
            }
        }

        if hb.should_release_lease {
            if let Some((topic, partition, offset)) = pending_sync_commit {
                if let Err(err) = self.session.commit(&topic, partition, offset, true).await {
                    warn!(
                        dataplane_id = %dp_id,
                        error = %err,
                        "Failed to flush synchronous Kafka offset commit on worker exit"
                    );
                }
            }
            self.lease.release_for(&dp_id, &self.owner_token).await;
        }
    }

    /// The `dataplane.push.delivery` checkpoint: each record is a use. A denial is retried, as it
    /// may be a fact that could not be read; `Err` when the relay has to stop.
    async fn admit(
        &self,
        cancel: &CancellationToken,
        hb: &mut RelayHeartbeats,
    ) -> Result<Option<UseReservation>, ()> {
        let Some(gate) = &self.gate else {
            return Ok(None);
        };
        let tp = &self.spec.transfer_process_id;
        let ttl = Duration::from_secs(self.spec.delivery_policy.policy_cache_ttl_secs);
        let mut attempt: usize = 0;
        loop {
            match gate
                .admit_with_ttl(DataAccessGate::PUSH_DELIVERY, tp, ttl)
                .await
            {
                Admission::Admitted(reservation) => return Ok(reservation),
                Admission::Exhausted { agreement_id } => {
                    gate.forget(tp);
                    self.signals.emit(DataplaneSignal::UsesExhausted {
                        transfer_process_id: tp.clone(),
                        agreement_id,
                    });
                    return Err(());
                }
                Admission::Denied(reason) => {
                    let max_retries = self.spec.delivery_policy.max_retries;
                    if self
                        .tracker
                        .record_transient_failure(&self.spec.dataplane_id, max_retries)
                        .await
                    {
                        self.emit_failed("DATAPLANE_POLICY_DENIED", reason.to_string())
                            .await;
                        return Err(());
                    }
                    if self.backoff_with_heartbeats(cancel, hb, attempt).await {
                        return Err(());
                    }
                    attempt = attempt.saturating_add(1);
                }
            }
        }
    }

    async fn renew_lease_or_stop(&self, hb: &mut RelayHeartbeats) -> bool {
        let dp_id = &self.spec.dataplane_id;
        match self.lease.renew_for(dp_id, &self.owner_token).await {
            LeaseRenewOutcome::Renewed => {
                hb.consecutive_lease_errors = 0;
                true
            }
            LeaseRenewOutcome::LostOwnership => {
                warn!(
                    dataplane_id = %dp_id,
                    "KafkaRelayWorker lost distributed lease; stopping local loop"
                );
                hb.should_release_lease = false;
                false
            }
            LeaseRenewOutcome::BackendError => {
                hb.consecutive_lease_errors = hb.consecutive_lease_errors.saturating_add(1);
                if hb.consecutive_lease_errors >= MAX_CONSECUTIVE_LEASE_ERRORS {
                    warn!(
                        dataplane_id = %dp_id,
                        errors = hb.consecutive_lease_errors,
                        "KafkaRelayWorker stopping after consecutive Redis lease errors"
                    );
                    hb.should_release_lease = false;
                    false
                } else {
                    true
                }
            }
        }
    }

    async fn is_still_started(&self) -> bool {
        let Some(svc) = &self.transfer_svc else {
            return true;
        };
        let Ok(urn) = Urn::from_str(&self.spec.dataplane_id) else {
            return true;
        };
        match svc.get_one(&UserInfo::system(), &urn).await {
            Ok(dto) if dto.inner.state == TransferState::Started => true,
            Ok(dto) => {
                info!(
                    dataplane_id = %self.spec.dataplane_id,
                    state = ?dto.inner.state,
                    "KafkaRelayWorker stopping: transfer transitioned out of Started"
                );
                false
            }
            Err(Errors::MissingResourceError { .. }) => {
                info!(
                    dataplane_id = %self.spec.dataplane_id,
                    "KafkaRelayWorker stopping: transfer record no longer exists"
                );
                false
            }
            Err(err) => {
                warn!(
                    dataplane_id = %self.spec.dataplane_id,
                    error = %err,
                    "KafkaRelayWorker transient error checking transfer state"
                );
                true
            }
        }
    }

    /// Delivers a single `KafkaRecord` to `sink_url` with retries, keeping lease renewal active
    /// throughout slow HTTP requests and retry backoff windows.
    async fn deliver_with_retries(
        &self,
        record: &KafkaRecord,
        sink_url: &str,
        sink_credentials: &ResolvedAuthCredentials,
        cancel: &CancellationToken,
        hb: &mut RelayHeartbeats,
    ) -> bool {
        let dp_id = &self.spec.dataplane_id;
        let max_retries = self.spec.delivery_policy.max_retries;
        let safe_sink_url = HttpDataProxy::redact_url(sink_url);
        let mut attempt: usize = 0;

        loop {
            match self.validate_sink_url(sink_url).await {
                Ok(()) => {}
                Err(SinkTargetError::InvalidUrl) => {
                    self.emit_failed("DATAPLANE_INVALID_TARGET_URL", "invalid consumer sink URL")
                        .await;
                    return false;
                }
                Err(SinkTargetError::Forbidden(reason)) => {
                    self.emit_failed("DATAPLANE_FORBIDDEN_TARGET", reason).await;
                    return false;
                }
                Err(SinkTargetError::ResolutionFailed) => {
                    if self
                        .tracker
                        .record_transient_failure(dp_id, max_retries)
                        .await
                    {
                        self.emit_failed(
                            "DATAPLANE_MAX_RETRIES_EXCEEDED",
                            "unable to resolve consumer sink host",
                        )
                        .await;
                        return false;
                    }
                    if self.backoff_with_heartbeats(cancel, hb, attempt).await {
                        return false;
                    }
                    attempt = attempt.saturating_add(1);
                    continue;
                }
            }

            let Some(outcome) = self
                .post_record_with_heartbeats(record, sink_url, sink_credentials, cancel, hb)
                .await
            else {
                return false;
            };

            match outcome {
                DeliveryOutcome::Delivered(status) => {
                    self.tracker.record_success(dp_id).await;
                    self.log_event(
                        LogLevel::Info,
                        format!(
                            "Relayed Kafka {}:{}@{} -> {} ({})",
                            record.topic, record.partition, record.offset, safe_sink_url, status
                        ),
                        record,
                        &safe_sink_url,
                        Some(status),
                    )
                    .await;
                    return true;
                }
                DeliveryOutcome::PermanentFailure { status, reason } => {
                    self.log_event(
                        LogLevel::Error,
                        format!("Permanent sink rejection ({status}): {reason}"),
                        record,
                        &safe_sink_url,
                        Some(status),
                    )
                    .await;
                    self.emit_failed(
                        "DATAPLANE_UPSTREAM_REJECTED",
                        format!("consumer sink rejected push with HTTP {status}"),
                    )
                    .await;
                    return false;
                }
                DeliveryOutcome::TransientFailure { status, reason } => {
                    let exceeded = self
                        .tracker
                        .record_transient_failure(dp_id, max_retries)
                        .await;
                    warn!(
                        dataplane_id = %dp_id,
                        attempt,
                        max_retries,
                        status = ?status,
                        reason = %reason,
                        exceeded,
                        "Transient failure delivering Kafka record to HTTP sink"
                    );
                    if exceeded {
                        self.log_event(
                            LogLevel::Error,
                            format!(
                                "Exceeded maxRetries ({max_retries}) delivering Kafka record: {reason}"
                            ),
                            record,
                            &safe_sink_url,
                            status,
                        )
                        .await;
                        self.emit_failed(
                            "DATAPLANE_MAX_RETRIES_EXCEEDED",
                            format!(
                                "Kafka HTTP sink delivery exceeded maxRetries ({max_retries}): {reason}"
                            ),
                        )
                        .await;
                        return false;
                    }

                    if self.backoff_with_heartbeats(cancel, hb, attempt).await {
                        return false;
                    }
                    attempt = attempt.saturating_add(1);
                }
            }
        }
    }

    async fn post_record_with_heartbeats(
        &self,
        record: &KafkaRecord,
        sink_url: &str,
        sink_credentials: &ResolvedAuthCredentials,
        cancel: &CancellationToken,
        hb: &mut RelayHeartbeats,
    ) -> Option<DeliveryOutcome> {
        let post_fut = self.post_record(record, sink_url, sink_credentials);
        tokio::pin!(post_fut);

        loop {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return None,
                outcome = &mut post_fut => return Some(outcome),
                _ = hb.lease_ticker.tick() => {
                    if !self.renew_lease_or_stop(hb).await {
                        return None;
                    }
                }
                _ = hb.state_ticker.tick() => {
                    if !self.is_still_started().await {
                        return None;
                    }
                }
            }
        }
    }

    async fn post_record(
        &self,
        record: &KafkaRecord,
        sink_url: &str,
        sink_credentials: &ResolvedAuthCredentials,
    ) -> DeliveryOutcome {
        let headers = Self::build_kafka_headers(record);
        let body = Bytes::from(record.payload.clone());

        let res = HttpProxyDriver::forward(
            self.client.as_ref(),
            Method::POST,
            sink_url,
            None,
            &headers,
            body,
            sink_credentials,
        )
        .await;

        match res {
            Ok(resp) if resp.status().is_success() => {
                DeliveryOutcome::Delivered(resp.status().as_u16())
            }
            Ok(resp) => {
                let status = resp.status();
                let code = status.as_u16();
                if status == StatusCode::REQUEST_TIMEOUT
                    || status == StatusCode::TOO_MANY_REQUESTS
                    || status.is_server_error()
                {
                    DeliveryOutcome::TransientFailure {
                        status: Some(code),
                        reason: format!("HTTP {code}"),
                    }
                } else {
                    DeliveryOutcome::PermanentFailure {
                        status: code,
                        reason: format!("HTTP {code}"),
                    }
                }
            }
            Err(err) => DeliveryOutcome::TransientFailure {
                status: None,
                reason: err.to_string(),
            },
        }
    }

    fn build_kafka_headers(record: &KafkaRecord) -> HeaderMap {
        let mut headers = HeaderMap::new();
        let content_type = if Self::looks_like_json(&record.payload) {
            "application/json"
        } else {
            "application/octet-stream"
        };
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(content_type));

        if let Ok(v) = HeaderValue::from_str(&record.topic) {
            headers.insert(HeaderName::from_static("x-kafka-topic"), v);
        }
        if let Ok(v) = HeaderValue::from_str(&record.partition.to_string()) {
            headers.insert(HeaderName::from_static("x-kafka-partition"), v);
        }
        if let Ok(v) = HeaderValue::from_str(&record.offset.to_string()) {
            headers.insert(HeaderName::from_static("x-kafka-offset"), v);
        }
        if let Some(ts) = record.timestamp_ms {
            if let Ok(v) = HeaderValue::from_str(&ts.to_string()) {
                headers.insert(HeaderName::from_static("x-kafka-timestamp"), v);
            }
        }
        if let Some(key_bytes) = &record.key {
            let encoded = match std::str::from_utf8(key_bytes) {
                Ok(utf8) if HeaderValue::from_str(utf8).is_ok() => utf8.to_string(),
                _ => format!("base64:{}", STANDARD.encode(key_bytes)),
            };
            if let Ok(v) = HeaderValue::from_str(&encoded) {
                headers.insert(HeaderName::from_static("x-kafka-key"), v);
            }
        }
        headers
    }

    fn extract_sink(
        egress: &DataplaneProxyEgress,
    ) -> Result<(String, ResolvedAuthCredentials), &'static str> {
        match egress {
            DataplaneProxyEgress::HttpProxy {
                path,
                token_type,
                token,
            }
            | DataplaneProxyEgress::DataClient {
                path,
                token_type,
                token,
            } if !path.trim().is_empty() => {
                let creds = match token.as_deref().filter(|t| !t.is_empty()) {
                    Some(tok) => match token_type.as_deref() {
                        None => ResolvedAuthCredentials::BearerToken {
                            token: tok.to_string(),
                        },
                        Some(kind) if kind.eq_ignore_ascii_case("Bearer") => {
                            ResolvedAuthCredentials::BearerToken {
                                token: tok.to_string(),
                            }
                        }
                        Some(kind) => ResolvedAuthCredentials::OAuth2 {
                            access_token: tok.to_string(),
                            token_type: kind.to_string(),
                            expires_at: None,
                            refresh_token: None,
                        },
                    },
                    None => ResolvedAuthCredentials::NoAuth,
                };
                Ok((path.clone(), creds))
            }
            _ => Err("missing or unsupported HTTP sink egress configuration"),
        }
    }

    async fn backoff_with_heartbeats(
        &self,
        cancel: &CancellationToken,
        hb: &mut RelayHeartbeats,
        attempt: usize,
    ) -> bool {
        let ms = self
            .backoff_ms
            .get(attempt)
            .copied()
            .or_else(|| self.backoff_ms.last().copied())
            .unwrap_or(250);
        let sleep = tokio::time::sleep(Duration::from_millis(ms));
        tokio::pin!(sleep);

        loop {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => return true,
                _ = &mut sleep => return false,
                _ = hb.lease_ticker.tick() => {
                    if !self.renew_lease_or_stop(hb).await {
                        return true;
                    }
                }
                _ = hb.state_ticker.tick() => {
                    if !self.is_still_started().await {
                        return true;
                    }
                }
            }
        }
    }

    async fn emit_failed(&self, code: &str, reason: impl Into<String>) {
        let reason = reason.into();
        error!(
            dataplane_id = %self.spec.dataplane_id,
            transfer_process_id = %self.spec.transfer_process_id,
            code,
            reason = %reason,
            "KafkaRelayWorker emitting Failed signal"
        );
        self.signals.emit(DataplaneSignal::Failed {
            transfer_process_id: self.spec.transfer_process_id.clone(),
            code: code.to_string(),
            reason,
        });
    }

    async fn log_event(
        &self,
        level: LogLevel,
        message: String,
        record: &KafkaRecord,
        safe_sink_url: &str,
        status: Option<u16>,
    ) {
        let allowed = level != LogLevel::Error;
        let denial_reason = (!allowed).then(|| message.clone());
        let event = NewTransferEvent {
            owner: self.spec.owner.clone(),
            transfer_id: self.spec.dataplane_id.clone(),
            level,
            component: "KafkaRelay".to_string(),
            message,
            data: Some(json!({
                "role": "PROVIDER",
                "mode": "PUSH",
                "ingress": "KafkaConsumer",
                "egress": "HttpSink",
                "topic": record.topic,
                "partition": record.partition,
                "offset": record.offset,
                "target": safe_sink_url,
                "status": status,
            })),
        };

        if let Some(audit_tx) = &self.audit_tx {
            if let Some(env) = DataplaneEvents::build_kafka_data_access_envelope(
                &self.spec,
                record,
                status,
                allowed,
                denial_reason,
            ) {
                audit_tx.try_send_envelope(env);
            }
            audit_tx.try_send(event);
            return;
        }

        DataplaneEvents::kafka_data_access(
            self.events.as_ref(),
            &self.spec,
            record,
            status,
            allowed,
            denial_reason,
        )
        .await;

        let Some(repo) = &self.repo else {
            return;
        };
        if let Err(e) = repo
            .get_transfer_events_repo()
            .create_transfer_event(&event)
            .await
        {
            error!("Failed to persist KafkaRelay transfer event: {e:?}");
        }
    }

    fn looks_like_json(payload: &[u8]) -> bool {
        let Ok(s) = std::str::from_utf8(payload) else {
            return false;
        };
        let trimmed = s.trim();
        if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
            return false;
        }
        serde_json::from_str::<serde::de::IgnoredAny>(trimmed).is_ok()
    }

    async fn validate_sink_url(&self, target: &str) -> Result<(), SinkTargetError> {
        let parsed = url::Url::parse(target).map_err(|_| SinkTargetError::InvalidUrl)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(SinkTargetError::Forbidden("unsupported target URL scheme"));
        }
        if parsed.host().is_none() {
            return Err(SinkTargetError::InvalidUrl);
        }
        if self.allow_private_egress {
            return Ok(());
        }
        self.client
            .validate_url(target)
            .await
            .map_err(|err| match err {
                DnsSafetyError::ForbiddenHost(reason) => SinkTargetError::Forbidden(reason),
                DnsSafetyError::ForbiddenPrivateIp => SinkTargetError::Forbidden(
                    "target host resolves to private, loopback, or reserved IP",
                ),
                DnsSafetyError::ResolutionFailed => SinkTargetError::ResolutionFailed,
            })?;
        Ok(())
    }
}
