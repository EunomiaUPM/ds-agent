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

//! Persistence of governance policies, at most one per resource.

use serde_json::Value;
use thiserror::Error;
use ymir_core::errors::{Outcome, RepoIntoErrors};

use crate::entities::governance::GovernancePolicy;

#[mockall::automock]
#[async_trait::async_trait]
pub trait GovernanceRepoTrait: Send + Sync {
    async fn get(&self, resource_id: &str) -> Outcome<Option<GovernancePolicy>>;
    /// The policies of any of `resource_ids`.
    async fn of_resources(&self, resource_ids: &[String]) -> Outcome<Vec<GovernancePolicy>>;
    /// Every policy; there is at most one per resource and few resources are governed.
    async fn all(&self) -> Outcome<Vec<GovernancePolicy>>;
    /// Creates the policy or replaces its content, raising its version.
    async fn put(&self, resource_id: &str, content: &Value) -> Outcome<GovernancePolicy>;
    /// Whether there was a policy to delete.
    async fn delete(&self, resource_id: &str) -> Outcome<bool>;
}

#[derive(Debug, Error)]
pub enum GovernanceRepoErrors {
    #[error("Error fetching governance policies. {0}")]
    Fetching(Box<dyn std::error::Error + Send + Sync>),
    #[error("Error saving a governance policy. {0}")]
    Saving(Box<dyn std::error::Error + Send + Sync>),
}

impl RepoIntoErrors for GovernanceRepoErrors {}
