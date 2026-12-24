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

//! The connector instances in use by the transfers.

use urn::Urn;
use ymir_core::errors::Outcome;

/// Instance `instance` in use by `transfer`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectorUse {
    pub transfer: Urn,
    pub instance: Urn,
}

/// Persistence of the uses; one is kept until the connector hears that it ended.
#[mockall::automock]
#[async_trait::async_trait]
pub trait ConnectorUseRepoTrait: Send + Sync + 'static {
    async fn keep(&self, used: &ConnectorUse) -> Outcome<()>;

    /// The use of `transfer`, if it is kept.
    async fn of_transfer(&self, transfer: &Urn) -> Outcome<Option<ConnectorUse>>;

    /// At most `limit` uses whose transfer is terminated or gone.
    async fn ended(&self, limit: u64) -> Outcome<Vec<ConnectorUse>>;

    async fn forget(&self, transfer: &Urn) -> Outcome<()>;
}
