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

//! Short-lived in-process cache of verified peer grant tokens and what they grant.

use std::time::Duration;

use chrono::{DateTime, Utc};
use common_access::facades::auth::grants::VerifiedPeer;
use ymir_cache::TtlMap;
use ymir_gnap::entities::received_grant;
use ymir_gnap::grant_request::access::ResourceAccess;

use super::TokenCacheTrait;
use crate::services::gate_token::types::CachedAccess;

/// The peer behind a token and, once checked, what it grants.
#[derive(Clone)]
struct CachedGrant {
    grant_id: String,
    peer: VerifiedPeer,
    granted: Option<Vec<ResourceAccess>>,
}

/// Validated GNAP tokens for a few seconds (never past the token's own expiry), by token hash;
/// a grant that changes drops its entry.
pub struct TokenAuthCache {
    by_hash: TtlMap<String, CachedGrant>,
    /// The token hash of each grant, to drop it when the grant changes.
    by_grant: TtlMap<String, String>,
    ttl: Duration,
}

impl Default for TokenAuthCache {
    fn default() -> Self {
        Self::new(Self::DEFAULT_TTL)
    }
}

impl TokenAuthCache {
    pub const DEFAULT_TTL: Duration = Duration::from_secs(5);
    const MAX_ENTRIES: usize = 4096;

    pub fn new(ttl: Duration) -> Self {
        Self {
            by_hash: TtlMap::new(ttl, Self::MAX_ENTRIES),
            by_grant: TtlMap::new(ttl, Self::MAX_ENTRIES),
            ttl,
        }
    }

    fn insert(
        &self,
        token_hash: String,
        grant: &received_grant::Model,
        peer: VerifiedPeer,
        granted: Option<Vec<ResourceAccess>>,
    ) {
        let Some(ttl) = self.ttl_until(grant.final_expires_at) else {
            return;
        };
        let previous = self
            .by_grant
            .insert_for(grant.id.clone(), token_hash.clone(), ttl);
        if let Some(previous) = previous.filter(|previous| *previous != token_hash) {
            self.by_hash.remove(&previous);
        }
        let cached = CachedGrant {
            grant_id: grant.id.clone(),
            peer,
            granted,
        };
        self.by_hash.insert_for(token_hash, cached, ttl);
    }

    /// The cache's lifetime, cut to the token's expiry; none once it has expired.
    fn ttl_until(&self, expires_at: Option<DateTime<Utc>>) -> Option<Duration> {
        let Some(expires_at) = expires_at else {
            return Some(self.ttl);
        };
        let left = (expires_at - Utc::now()).to_std().ok()?;
        (!left.is_zero()).then(|| left.min(self.ttl))
    }
}

impl TokenCacheTrait for TokenAuthCache {
    fn get_peer(&self, token_hash: &str) -> Option<VerifiedPeer> {
        self.by_hash.get(token_hash).map(|cached| cached.peer)
    }

    /// Only once what the token grants is known.
    fn get_authorized(&self, token_hash: &str) -> Option<CachedAccess> {
        let cached = self.by_hash.get(token_hash)?;
        Some(CachedAccess {
            grant_id: cached.grant_id,
            peer: cached.peer,
            granted: cached.granted?,
        })
    }

    /// Keeps what it grants if it was already known.
    fn put_peer(&self, token_hash: String, grant: &received_grant::Model, peer: &VerifiedPeer) {
        let granted = self
            .by_hash
            .get(&token_hash)
            .and_then(|cached| cached.granted);
        self.insert(token_hash, grant, peer.clone(), granted);
    }

    fn put_authorized(
        &self,
        token_hash: String,
        grant: &received_grant::Model,
        peer: VerifiedPeer,
        granted: Vec<ResourceAccess>,
    ) {
        self.insert(token_hash, grant, peer, Some(granted));
    }

    fn invalidate_grant(&self, grant_id: &str) {
        if let Some(token_hash) = self.by_grant.remove(grant_id) {
            self.by_hash.remove(&token_hash);
        }
    }
}
