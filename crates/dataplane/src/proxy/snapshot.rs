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

//! Consolidates the live uses into Postgres every minute (A5).

use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use ymir_core::errors::Outcome;
use ymir_module_loader::workers::BackgroundWorker;

use crate::proxy::usage::UsageCounter;

pub struct UsageSnapshotWorker {
    usage: Arc<UsageCounter>,
}

impl UsageSnapshotWorker {
    const INTERVAL: Duration = Duration::from_secs(60);

    pub fn new(usage: Arc<UsageCounter>) -> Self {
        Self { usage }
    }
}

#[async_trait::async_trait]
impl BackgroundWorker for UsageSnapshotWorker {
    fn name(&self) -> &'static str {
        "dataplane-usage-snapshot"
    }

    async fn run(self: Box<Self>, token: CancellationToken) -> Outcome<()> {
        let mut ticker = tokio::time::interval(Self::INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = token.cancelled() => {
                    self.usage.consolidate().await;
                    return Ok(());
                }
                _ = ticker.tick() => { self.usage.consolidate().await; }
            }
        }
    }
}
