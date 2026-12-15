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

//! The outbox towards auth: one row per dataset, the newest projection wins.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use thiserror::Error;
use ymir_core::errors::{Outcome, RepoIntoErrors};

use crate::entities::auth_projection::AuthProjection;

#[mockall::automock]
#[async_trait::async_trait]
pub trait AuthOutboxRepoTrait: Send + Sync {
    /// Stores the projection as the next version, due now.
    async fn enqueue(&self, resource_id: &str, requirements: &[String]) -> Outcome<AuthProjection>;
    /// Projections not delivered yet whose next attempt is due, oldest first.
    async fn due(&self, now: DateTime<Utc>, limit: u64) -> Outcome<Vec<AuthProjection>>;
    /// Marks `version` delivered; a newer version stays due.
    async fn delivered(&self, resource_id: &str, version: i64) -> Outcome<()>;
    /// Counts a failed attempt of `version` and sets when to try again.
    async fn failed(&self, resource_id: &str, version: i64, next: DateTime<Utc>) -> Outcome<()>;
    /// The latest requirements of each of `resource_ids` that has any.
    async fn requirements(&self, resource_ids: &[String]) -> Outcome<HashMap<String, Vec<String>>>;
}

#[derive(Debug, Error)]
pub enum AuthOutboxRepoErrors {
    #[error("Error reading the auth outbox. {0}")]
    Fetching(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error writing the auth outbox. {0}")]
    Saving(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for AuthOutboxRepoErrors {}
