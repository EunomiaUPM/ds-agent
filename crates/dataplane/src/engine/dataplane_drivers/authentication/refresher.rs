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

//! Singleflight live OAuth2 token refresher shared by `HttpDataProxy` and `OAuthBearerConsumerContext`.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::engine::runtime_parameters::KeystoreLookup;
use connector_api::ConnectorInstanceFacadeTrait;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_keystore::SecretStoreTrait;

use crate::engine::dataplane_drivers::authentication::oauth::OauthAuthenticator;
use crate::engine::dataplane_manager::dataplane_runtime::{
    DataplaneRuntime, ResolvedAuthCredentials, RuntimeSecretVault,
};
use crate::entities::dataplane_transfers::EditDataplaneTransferDto;
use crate::errors::DataplaneError;
use crate::services::dataplane_transfers::DataplaneTransferServiceTrait;

const MAX_INFLIGHT_LOCKS: usize = 1024;

/// Coordinates live OAuth2 token refresh across concurrent HTTP proxy requests and Kafka callbacks
/// so at most one IdP refresh call runs per `dataplane_id` at a time.
pub struct OAuthTokenRefresher {
    transfer_svc: Arc<dyn DataplaneTransferServiceTrait>,
    connector_svc: Arc<dyn ConnectorInstanceFacadeTrait>,
    keystore: Option<Arc<dyn KeystoreLookup>>,
    secret_store: Option<Arc<dyn SecretStoreTrait>>,
    allow_private_egress: bool,
    accept_invalid_certs: bool,
    inflight: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl OAuthTokenRefresher {
    pub fn new(
        transfer_svc: Arc<dyn DataplaneTransferServiceTrait>,
        connector_svc: Arc<dyn ConnectorInstanceFacadeTrait>,
    ) -> Self {
        Self {
            transfer_svc,
            connector_svc,
            keystore: None,
            secret_store: None,
            allow_private_egress: false,
            accept_invalid_certs: false,
            inflight: Mutex::new(HashMap::new()),
        }
    }

    pub fn with_keystore(mut self, keystore: Arc<dyn KeystoreLookup>) -> Self {
        self.keystore = Some(keystore);
        self
    }

    pub fn with_secret_store(mut self, store: Arc<dyn SecretStoreTrait>) -> Self {
        self.secret_store = Some(store);
        self
    }

    pub fn with_allow_private_egress(mut self, allow: bool) -> Self {
        self.allow_private_egress = allow;
        self
    }

    pub fn with_accept_invalid_certs(mut self, accept: bool) -> Self {
        self.accept_invalid_certs = accept;
        self
    }

    /// Returns `true` when `credentials` is an `OAuth2` token whose `expires_at` is within
    /// [`OauthAuthenticator::EXPIRY_BUFFER_SECS`] of the current clock.
    pub fn needs_proactive_refresh(credentials: &ResolvedAuthCredentials) -> bool {
        let ResolvedAuthCredentials::OAuth2 {
            expires_at: Some(exp),
            ..
        } = credentials
        else {
            return false;
        };
        let now = Self::now_secs();
        *exp <= now.saturating_add(OauthAuthenticator::EXPIRY_BUFFER_SECS)
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn lock_for(&self, dataplane_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut guard = self.inflight.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() >= MAX_INFLIGHT_LOCKS {
            guard.retain(|_, v| Arc::strong_count(v) > 1);
        }
        guard
            .entry(dataplane_id.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    /// Refreshes the transfer's OAuth2 token once per concurrent flight, vaults the rotated secret,
    /// and updates `dataplane_transfers.flow_control` + L1/Redis caches.
    pub async fn refresh(
        &self,
        dataplane_id: &Urn,
        stale_access_token: Option<&str>,
        force: bool,
    ) -> Outcome<ResolvedAuthCredentials> {
        let lock = self.lock_for(dataplane_id.as_ref());
        let _flight = lock.lock().await;

        let dataplane = self
            .transfer_svc
            .get_one(&UserInfo::system(), dataplane_id)
            .await?;
        let raw_runtime = dataplane
            .inner
            .flow_control
            .as_ref()
            .and_then(|v| serde_json::from_value::<DataplaneRuntime>(v.clone()).ok())
            .unwrap_or_default();

        let mut runtime = match (&self.keystore, &self.secret_store) {
            (Some(ks), _) => {
                RuntimeSecretVault::resolve_with_lookup(raw_runtime, ks, &dataplane.inner.user_id)
                    .await
            }
            (None, Some(store)) => {
                RuntimeSecretVault::new(store.as_ref(), &dataplane.inner.user_id)
                    .resolve(raw_runtime)
                    .await
            }
            (None, None) => raw_runtime,
        };

        if let ResolvedAuthCredentials::OAuth2 {
            access_token,
            expires_at,
            ..
        } = &runtime.auth
        {
            let fresh_by_clock = expires_at.is_some_and(|exp| {
                exp > Self::now_secs().saturating_add(OauthAuthenticator::EXPIRY_BUFFER_SECS)
            });
            let rotated_by_peer_flight =
                stale_access_token.is_some_and(|stale| stale != access_token.as_str());
            if (!force && fresh_by_clock) || (force && rotated_by_peer_flight) {
                return Ok(runtime.auth);
            }
        }

        let connector_id = dataplane
            .inner
            .connector_instance_id
            .as_deref()
            .ok_or(DataplaneError::ConnectorNotAvailable)?;
        let connector_urn =
            Urn::from_str(connector_id).map_err(|_| DataplaneError::ConnectorNotAvailable)?;
        let connector = self
            .connector_svc
            .get_instance_by_id(&connector_urn)
            .await?
            .ok_or(DataplaneError::ConnectorNotAvailable)?;

        let authenticator = OauthAuthenticator::new(self.keystore.clone());
        let refreshed = authenticator
            .obtain_credentials(
                &connector,
                Some(&runtime.auth),
                self.allow_private_egress,
                self.accept_invalid_certs,
            )
            .await?;

        runtime.auth = refreshed.clone();
        let persisted_runtime = match &self.secret_store {
            Some(store) => {
                RuntimeSecretVault::new(store.as_ref(), &dataplane.inner.user_id)
                    .export(&runtime, &dataplane.inner.id)
                    .await?
            }
            None => runtime,
        };
        let flow_control = serde_json::to_value(&persisted_runtime).map_err(|e| {
            DataplaneError::RuntimeSerializationFailed {
                reason: e.to_string(),
            }
        })?;
        self.transfer_svc
            .edit(
                &UserInfo::system(),
                dataplane_id,
                &EditDataplaneTransferDto {
                    flow_control: Some(flow_control),
                    ..Default::default()
                },
            )
            .await?;

        Ok(refreshed)
    }
}
