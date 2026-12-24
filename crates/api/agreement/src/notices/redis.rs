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

//! Notices over Redis pub/sub on `dp:agreement:changed`, and who picks them.

use std::sync::Arc;

use async_trait::async_trait;
use futures_util::StreamExt;
use ymir_cache::entity::{CacheBackend, CacheConfig, CacheSecrets};
use ymir_core::errors::{Errors, Outcome};

use super::{AgreementChange, AgreementChanges, AgreementNoticesTrait, NoAgreementNotices};

/// Picks the notices of a process.
pub struct AgreementNotices;

impl AgreementNotices {
    /// Over Redis when the cache is Redis, with the vault's credentials; else none.
    pub fn open(
        cache: &CacheConfig,
        secrets: Option<&CacheSecrets>,
    ) -> Outcome<Arc<dyn AgreementNoticesTrait>> {
        Ok(match cache.backend {
            CacheBackend::Redis => {
                Arc::new(RedisAgreementNotices::open(&cache.redis_url(secrets))?)
            }
            _ => Arc::new(NoAgreementNotices),
        })
    }
}

/// Notices over Redis pub/sub.
pub struct RedisAgreementNotices {
    client: ::redis::Client,
}

impl RedisAgreementNotices {
    pub const CHANNEL: &'static str = "dp:agreement:changed";

    pub fn open(url: &str) -> Outcome<Self> {
        let client = ::redis::Client::open(url)
            .map_err(|e| Errors::crazy("agreement notices: bad redis url").with_source(e))?;
        Ok(Self { client })
    }
}

#[async_trait]
impl AgreementNoticesTrait for RedisAgreementNotices {
    async fn publish(&self, change: &AgreementChange) {
        let sent = async {
            let payload = serde_json::to_string(change).map_err(|e| e.to_string())?;
            let mut conn = self
                .client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| e.to_string())?;
            ::redis::cmd("PUBLISH")
                .arg(Self::CHANNEL)
                .arg(payload)
                .query_async::<i64>(&mut conn)
                .await
                .map_err(|e| e.to_string())
        };
        if let Err(e) = sent.await {
            tracing::warn!(agreement = %change.agreement_id, error = %e, "agreement notice lost");
        }
    }

    async fn subscribe(&self) -> Outcome<AgreementChanges> {
        let mut pubsub = self
            .client
            .get_async_pubsub()
            .await
            .map_err(|e| Errors::crazy("agreement notices: no redis").with_source(e))?;
        pubsub
            .subscribe(Self::CHANNEL)
            .await
            .map_err(|e| Errors::crazy("agreement notices: no subscription").with_source(e))?;
        let changes = pubsub.into_on_message().filter_map(|msg| async move {
            let payload: String = msg.get_payload().ok()?;
            serde_json::from_str(&payload).ok()
        });
        Ok(Box::pin(changes))
    }
}
