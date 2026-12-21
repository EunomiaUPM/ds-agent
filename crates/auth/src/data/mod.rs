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

//! Repositories and migrations: ymir's tables plus `registered_datasets`, the only one of its own.

mod m20261028_120000_registered_dataset;
mod registered_dataset_repo;
mod registered_dataset_repo_trait;
mod repo;
mod repo_trait;

pub use registered_dataset_repo_trait::{
    MockRegisteredDatasetRepoTrait, RegisteredDatasetRepoTrait,
};
pub use repo::AuthRepoForSql;
pub use repo_trait::{AuthRepoTrait, MockAuthRepoTrait};

use sea_orm_migration::MigrationTrait;
use ymir_data::migrations::{received, sent, shared};

/// Auth tables, in creation order.
pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
    let own: Box<dyn MigrationTrait> = Box::new(m20261028_120000_registered_dataset::Migration);
    [
        shared::participant(),
        shared::participant_relation(),
        shared::resource_request(),
        vec![own],
        received::migrations(),
        sent::migrations(),
    ]
    .into_iter()
    .flatten()
    .collect()
}
