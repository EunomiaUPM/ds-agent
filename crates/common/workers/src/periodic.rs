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

//! A task that runs every so often until the process stops.

use std::time::Duration;

use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use ymir_core::errors::Outcome;
use ymir_module_loader::BackgroundWorker;

/// What to do and how often.
#[async_trait::async_trait]
pub trait PeriodicTaskTrait: Send + Sync + 'static {
    fn name(&self) -> &'static str;

    fn every(&self) -> Duration;

    /// One round; it handles its own errors, since the next round comes anyway.
    async fn tick(&self);

    /// Runs once when the process stops, to close what the task keeps open.
    async fn on_stop(&self) {}
}

/// Runs a task on its clock: the first round at once, and rounds missed by a slow one skipped.
pub struct PeriodicWorker<T> {
    task: T,
}

impl<T: PeriodicTaskTrait> PeriodicWorker<T> {
    pub fn new(task: T) -> Self {
        Self { task }
    }
}

#[async_trait::async_trait]
impl<T: PeriodicTaskTrait> BackgroundWorker for PeriodicWorker<T> {
    fn name(&self) -> &'static str {
        self.task.name()
    }

    async fn run(self: Box<Self>, token: CancellationToken) -> Outcome<()> {
        let mut ticker = tokio::time::interval(self.task.every());
        ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = token.cancelled() => break,
                _ = ticker.tick() => self.task.tick().await,
            }
        }
        self.task.on_stop().await;
        Ok(())
    }
}
