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

//! Drains the outbox towards auth: due projections are sent, failed ones wait their backoff.

use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use ymir_core::errors::Outcome;
use ymir_module_loader::BackgroundWorker;

use crate::services::registry::RegistryServiceTrait;

pub struct AuthOutboxWorker {
    registry: Arc<dyn RegistryServiceTrait>,
}

impl AuthOutboxWorker {
    const INTERVAL: Duration = Duration::from_secs(10);
    const BATCH: u64 = 50;

    pub fn new(registry: Arc<dyn RegistryServiceTrait>) -> Self {
        Self { registry }
    }

    /// Delivers batch after batch until fewer than a batch were due.
    pub async fn drain(&self) -> usize {
        let mut total = 0;
        loop {
            match self.registry.deliver(Self::BATCH).await {
                Ok(n) => {
                    total += n;
                    if u64::try_from(n).unwrap_or(u64::MAX) < Self::BATCH {
                        return total;
                    }
                }
                Err(e) => {
                    tracing::warn!(error = %e, "auth outbox not drained");
                    return total;
                }
            }
        }
    }
}

#[async_trait::async_trait]
impl BackgroundWorker for AuthOutboxWorker {
    fn name(&self) -> &'static str {
        "catalog-auth-outbox"
    }

    async fn run(self: Box<Self>, token: CancellationToken) -> Outcome<()> {
        let mut ticker = tokio::time::interval(Self::INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = token.cancelled() => return Ok(()),
                _ = ticker.tick() => { self.drain().await; }
            }
        }
    }
}
