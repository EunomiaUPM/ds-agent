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

use ymir_core::errors::Outcome;

/// Persistence of the uses of the instances. The database refuses to delete an instance in use.
#[mockall::automock]
#[async_trait::async_trait]
pub trait ConnectorUseRepoTrait: Send + Sync {
    /// Keeps that `transfer` uses `instance`; a missing-resource error without that instance.
    async fn start(&self, instance: &str, transfer: &str) -> Outcome<()>;

    async fn end(&self, instance: &str, transfer: &str) -> Outcome<()>;

    /// How many transfers use `instance`.
    async fn count(&self, instance: &str) -> Outcome<u64>;
}
