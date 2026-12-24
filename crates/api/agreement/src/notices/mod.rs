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

//! The notice that an agreement changed state, so every replica drops what it caches of it and
//! cuts its transfers. A lost notice is bounded by the short life of the caches.

#[cfg(feature = "redis")]
mod redis;

use std::pin::Pin;

use async_trait::async_trait;
use futures_util::Stream;
use serde::{Deserialize, Serialize};
use ymir_core::errors::Outcome;

use crate::AgreementState;

#[cfg(feature = "redis")]
pub use redis::{AgreementNotices, RedisAgreementNotices};

/// Agreement `agreement_id` is now in `state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgreementChange {
    pub agreement_id: String,
    pub state: AgreementState,
}

pub type AgreementChanges = Pin<Box<dyn Stream<Item = AgreementChange> + Send>>;

/// Publishes and hears agreement changes.
#[mockall::automock]
#[async_trait]
pub trait AgreementNoticesTrait: Send + Sync {
    /// Best effort: a failure is logged, the caches expire on their own.
    async fn publish(&self, change: &AgreementChange);

    /// The changes from now on; the stream ends when the connection drops.
    async fn subscribe(&self) -> Outcome<AgreementChanges>;
}

/// No notices: a process without Redis, where the caches' short life is the only bound.
pub struct NoAgreementNotices;

#[async_trait]
impl AgreementNoticesTrait for NoAgreementNotices {
    async fn publish(&self, _change: &AgreementChange) {}

    async fn subscribe(&self) -> Outcome<AgreementChanges> {
        Ok(Box::pin(futures_util::stream::pending()))
    }
}
