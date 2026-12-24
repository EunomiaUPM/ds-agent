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

//! What the connector gets from others: the catalog that hosts it, and who knows the transfers
//! under way.

use std::sync::{Arc, OnceLock};

use common_access::facades::catalog::CatalogFacadeTrait;
use urn::Urn;
use ymir_core::errors::Outcome;

/// Port queried before deleting a connector instance so in-flight transfers are never orphaned.
#[mockall::automock]
#[async_trait::async_trait]
pub trait ActiveTransferGuard: Send + Sync + 'static {
    /// Number of non-terminated dataplane transfers currently referencing `instance_id`.
    async fn count_active_transfers(&self, instance_id: &Urn) -> Outcome<u64>;
}

/// Late-bound [`ActiveTransferGuard`] of the monolith, where the catalog is composed before the
/// dataplane that answers. Defaults to `0` until bound.
#[derive(Default)]
pub struct LateBoundTransferGuard {
    inner: OnceLock<Arc<dyn ActiveTransferGuard>>,
}

impl LateBoundTransferGuard {
    pub fn new() -> Self {
        Self {
            inner: OnceLock::new(),
        }
    }

    pub fn bind(&self, guard: Arc<dyn ActiveTransferGuard>) {
        let _ = self.inner.set(guard);
    }
}

#[async_trait::async_trait]
impl ActiveTransferGuard for LateBoundTransferGuard {
    async fn count_active_transfers(&self, instance_id: &Urn) -> Outcome<u64> {
        match self.inner.get() {
            Some(guard) => guard.count_active_transfers(instance_id).await,
            None => Ok(0),
        }
    }
}

/// What the catalog gives the connector.
#[derive(Clone)]
pub struct ConnectorPorts {
    pub catalog: Arc<dyn CatalogFacadeTrait>,
    /// Asked before deleting an instance; with none, an instance in use can be deleted.
    pub transfer_guard: Option<Arc<dyn ActiveTransferGuard>>,
}
