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

use async_trait::async_trait;
use common_access::registered_dataset::Model;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

/// The datasets the catalog has registered with the AS.
#[mockall::automock]
#[async_trait]
pub trait RegisteredDatasetRepoTrait: Send + Sync + 'static {
    /// Leaves exactly `datasets` registered.
    async fn replace_all(&self, datasets: Vec<Model>) -> Outcome<()>;
    /// Inserts or updates `datasets` by id without touching other rows.
    async fn upsert_datasets(&self, datasets: Vec<Model>) -> Outcome<()>;
    /// Removes any registered datasets whose id is in `ids`.
    async fn delete_datasets(&self, ids: &[String]) -> Outcome<()>;
    /// The registered datasets among `ids`.
    async fn get_by_ids(&self, ids: &[String]) -> Outcome<Vec<Model>>;
    /// Every registered dataset; locations are matched by path, which the caller does.
    async fn get_all(&self) -> Outcome<Vec<Model>>;
    /// The received grants that give a dataset `user` sees: its own, of a role below, or not
    /// private. Postgres only (`jsonb_array_elements`).
    async fn grants_seen_by(&self, user: &UserInfo) -> Outcome<Vec<String>>;
}
