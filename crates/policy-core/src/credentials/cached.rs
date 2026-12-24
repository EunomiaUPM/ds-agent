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

//! Short-TTL cache decorator over [`PeerCredentialsTrait`] so data-plane bursts do not hammer auth.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use policy_spi::entities::{HeldCredentials, VerifiedCredential};
use policy_spi::services::credentials::PeerCredentialsTrait;
use ymir_core::errors::Outcome;

use crate::CredentialSource;

/// Caches verified credentials per participant for a bounded TTL; failures are never cached.
pub struct CachedPeerCredentials {
    inner: Arc<dyn PeerCredentialsTrait>,
    ttl: Duration,
    entries: RwLock<HashMap<String, (Instant, Vec<VerifiedCredential>)>>,
}

impl CachedPeerCredentials {
    pub const DEFAULT_TTL: Duration = Duration::from_secs(10);
    const MAX_ENTRIES: usize = 4096;

    /// Creates a TTL-bounded credential cache around `inner`.
    pub fn new(inner: Arc<dyn PeerCredentialsTrait>, ttl: Duration) -> Self {
        Self {
            inner,
            ttl,
            entries: RwLock::new(HashMap::new()),
        }
    }

    /// Drops the cached credentials of `participant_id` after a revocation or agreement end.
    pub fn evict(&self, participant_id: &str) {
        if let Ok(mut guard) = self.entries.write() {
            guard.remove(participant_id);
        }
    }

    /// Resolves credentials honoring a per-call `ttl` (`Duration::ZERO` bypasses the cache).
    pub async fn credentials_with_ttl(
        &self,
        participant_id: &str,
        ttl: Duration,
    ) -> Outcome<Vec<VerifiedCredential>> {
        if let Some(cached) = self.read_cached(participant_id, ttl) {
            return Ok(cached);
        }
        let fetched = self.inner.credentials(participant_id).await?;
        self.write_cached(participant_id, &fetched, ttl);
        Ok(fetched)
    }

    fn read_cached(&self, participant_id: &str, ttl: Duration) -> Option<Vec<VerifiedCredential>> {
        // Zero TTL forces live lookups on every access for connectors disabling L1 caching.
        if ttl.is_zero() {
            return None;
        }
        let guard = self.entries.read().ok()?;
        let (at, held) = guard.get(participant_id)?;
        (at.elapsed() < ttl).then(|| held.clone())
    }

    fn write_cached(&self, participant_id: &str, held: &[VerifiedCredential], ttl: Duration) {
        if ttl.is_zero() {
            return;
        }
        if let Ok(mut guard) = self.entries.write() {
            // Sweep expired entries once the map hits its cap to bound memory under churn.
            if guard.len() >= Self::MAX_ENTRIES {
                guard.retain(|_, (at, _)| at.elapsed() < ttl);
            }
            guard.insert(participant_id.to_string(), (Instant::now(), held.to_vec()));
        }
    }
}

#[async_trait::async_trait]
impl PeerCredentialsTrait for CachedPeerCredentials {
    async fn credentials(&self, participant_id: &str) -> Outcome<Vec<VerifiedCredential>> {
        self.credentials_with_ttl(participant_id, self.ttl).await
    }
}

/// Optional [`CachedPeerCredentials`] wrapper built from a [`CredentialSource`] for PEP lookups.
pub struct CachedCredentialSource {
    port: Option<CachedPeerCredentials>,
}

impl CachedCredentialSource {
    /// Wraps `source`'s underlying port in a [`CachedPeerCredentials`] when one is wired.
    pub fn from_source(source: &CredentialSource, default_ttl: Duration) -> Self {
        Self {
            port: source
                .port()
                .cloned()
                .map(|inner| CachedPeerCredentials::new(inner, default_ttl)),
        }
    }

    /// Invalidates any cached credentials held for `participant_id`.
    pub fn evict(&self, participant_id: &str) {
        if let Some(port) = &self.port {
            port.evict(participant_id);
        }
    }

    /// Resolves `participant`'s credentials honoring `ttl`; failures return `Unknown`, never cached.
    pub async fn of_with_ttl(&self, participant: &str, ttl: Duration) -> Option<HeldCredentials> {
        let port = self.port.as_ref()?;
        match port.credentials_with_ttl(participant, ttl).await {
            Ok(held) => Some(HeldCredentials::Verified(held)),
            Err(e) => {
                tracing::warn!(participant, error = %e, "credentials could not be asked");
                Some(HeldCredentials::Unknown)
            }
        }
    }
}
