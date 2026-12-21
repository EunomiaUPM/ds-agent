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

//! Ends as EXPIRED the agreements whose `valid_until` passed, in batches; it never re-evaluates
//! credentials, since no peer is there to present them.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio_util::sync::CancellationToken;
use ymir_core::errors::Outcome;
use ymir_module_loader::BackgroundWorker;

use crate::services::agreement::AgreementServiceTrait;

pub struct ExpiryMonitor {
    agreements: Arc<dyn AgreementServiceTrait>,
}

impl ExpiryMonitor {
    const INTERVAL: Duration = Duration::from_secs(30);
    const BATCH: u64 = 100;

    pub fn new(agreements: Arc<dyn AgreementServiceTrait>) -> Self {
        Self { agreements }
    }

    /// Expires batch after batch until none is due.
    pub async fn sweep(&self) -> usize {
        let mut total = 0;
        loop {
            match self.agreements.expire_due(Utc::now(), Self::BATCH).await {
                Ok(0) => return total,
                Ok(n) => {
                    total += n;
                    tracing::info!(count = n, "agreements expired");
                    if u64::try_from(n).unwrap_or(u64::MAX) < Self::BATCH {
                        return total;
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "agreement expiry failed");
                    return total;
                }
            }
        }
    }
}

#[async_trait::async_trait]
impl BackgroundWorker for ExpiryMonitor {
    fn name(&self) -> &'static str {
        "agreement-expiry"
    }

    async fn run(self: Box<Self>, token: CancellationToken) -> Outcome<()> {
        let mut ticker = tokio::time::interval(Self::INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = token.cancelled() => return Ok(()),
                _ = ticker.tick() => { self.sweep().await; }
            }
        }
    }
}
