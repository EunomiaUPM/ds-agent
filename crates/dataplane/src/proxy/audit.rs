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

//! Non-blocking bounded queue of the proxy's audit events; `workers::ProxyAuditWorker` drains it.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use events::EventEnvelope;
use tokio::sync::mpsc;
use tracing::warn;

use crate::data::sea_orm::orm::transfer_event::NewTransferEvent;

#[allow(clippy::large_enum_variant)]
pub(crate) enum ProxyAuditItem {
    TransferEvent(NewTransferEvent),
    TelemetryEnvelope(EventEnvelope),
}

/// Non-blocking handle used by `HttpDataProxy` to enqueue diagnostic events off request paths.
#[derive(Clone)]
pub struct ProxyAuditSender {
    tx: mpsc::Sender<ProxyAuditItem>,
    dropped: Arc<AtomicU64>,
}

/// The other end of the queue, for the worker.
pub(crate) type ProxyAuditQueue = mpsc::Receiver<ProxyAuditItem>;

impl ProxyAuditSender {
    /// A queue of `capacity` events; past it they are dropped.
    pub(crate) fn open(capacity: usize) -> (Self, ProxyAuditQueue) {
        let (tx, rx) = mpsc::channel(capacity.max(1));
        let sender = Self {
            tx,
            dropped: Arc::new(AtomicU64::new(0)),
        };
        (sender, rx)
    }

    pub fn try_send(&self, event: NewTransferEvent) {
        self.enqueue(ProxyAuditItem::TransferEvent(event));
    }

    /// Enqueues a canonical dataplane event envelope for batched background emission.
    pub fn try_send_envelope(&self, envelope: EventEnvelope) {
        self.enqueue(ProxyAuditItem::TelemetryEnvelope(envelope));
    }

    fn enqueue(&self, item: ProxyAuditItem) {
        if self.tx.try_send(item).is_err() {
            let count = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            if count == 1 || count.is_multiple_of(256) {
                warn!(
                    dropped = count,
                    "Dataplane audit event queue full; dropping event"
                );
            }
        }
    }
}
