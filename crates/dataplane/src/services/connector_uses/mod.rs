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

//! What the connector hears of the transfers: which instance each uses, and when it no longer does.

pub mod service;

pub use service::ConnectorUsesService;

use urn::Urn;
use ymir_core::errors::Outcome;

/// Tells the connector which of its instances are in use, so it does not delete them.
#[mockall::automock]
#[async_trait::async_trait]
pub trait ConnectorUsesServiceTrait: Send + Sync + 'static {
    /// `transfer` uses `instance`; an error means the connector did not hear it, so the transfer
    /// must not start.
    async fn start(&self, instance: &Urn, transfer: &Urn) -> Outcome<()>;

    /// `transfer` ended. Best effort: what the connector does not hear now, it hears in
    /// [`catch_up`](Self::catch_up).
    async fn end(&self, transfer: &Urn);

    /// Tells the connector of at most `limit` ended transfers it has not heard of; how many.
    async fn catch_up(&self, limit: u64) -> Outcome<usize>;
}
