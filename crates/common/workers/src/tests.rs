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

//! `PeriodicWorker` on a paused clock, over a task that counts its rounds, and `WorkersOnce`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio_util::sync::CancellationToken;
use ymir_module_loader::BackgroundWorker;

use crate::{PeriodicTaskTrait, PeriodicWorker, WorkersOnce};

const EVERY: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Counts {
    rounds: AtomicU64,
    stops: AtomicU64,
}

/// Its first round takes `lasts`.
struct Counter {
    counts: Arc<Counts>,
    lasts: Duration,
}

#[async_trait::async_trait]
impl PeriodicTaskTrait for Counter {
    fn name(&self) -> &'static str {
        "counter"
    }

    fn every(&self) -> Duration {
        EVERY
    }

    async fn tick(&self) {
        if self.counts.rounds.fetch_add(1, Ordering::Relaxed) == 0 {
            tokio::time::sleep(self.lasts).await;
        }
    }

    async fn on_stop(&self) {
        self.counts.stops.fetch_add(1, Ordering::Relaxed);
    }
}

/// Rounds and stops of a worker that runs for `time`.
async fn run_for(time: Duration, lasts: Duration) -> (u64, u64) {
    let counts = Arc::new(Counts::default());
    let worker = Box::new(PeriodicWorker::new(Counter {
        counts: counts.clone(),
        lasts,
    }));
    let token = CancellationToken::new();
    let running = tokio::spawn(worker.run(token.clone()));
    tokio::time::sleep(time).await;
    token.cancel();
    running.await.unwrap().unwrap();
    (
        counts.rounds.load(Ordering::Relaxed),
        counts.stops.load(Ordering::Relaxed),
    )
}

/// The first round does not wait for the clock.
#[tokio::test(start_paused = true)]
async fn first_round_runs_at_once() {
    let (rounds, _) = run_for(Duration::from_secs(1), Duration::ZERO).await;
    assert_eq!(rounds, 1);
}

/// One round per interval after the first.
#[tokio::test(start_paused = true)]
async fn runs_every_interval() {
    let (rounds, _) = run_for(Duration::from_secs(35), Duration::ZERO).await;
    assert_eq!(rounds, 4);
}

/// A round of 25 s misses two: one runs late and the other is skipped.
#[tokio::test(start_paused = true)]
async fn missed_rounds_are_skipped() {
    let (rounds, _) = run_for(Duration::from_secs(29), Duration::from_secs(25)).await;
    assert_eq!(rounds, 2);
}

/// The task closes what it keeps open once, when the process stops.
#[tokio::test(start_paused = true)]
async fn stops_once() {
    let (_, stops) = run_for(Duration::from_secs(15), Duration::ZERO).await;
    assert_eq!(stops, 1);
}

/// The workers of a module are handed over once.
#[test]
fn workers_are_handed_over_once() {
    let task = Counter {
        counts: Arc::default(),
        lasts: Duration::ZERO,
    };
    let workers = WorkersOnce::new(vec![Box::new(PeriodicWorker::new(task))]);
    assert_eq!(workers.take().len(), 1);
    assert!(workers.take().is_empty());
}
