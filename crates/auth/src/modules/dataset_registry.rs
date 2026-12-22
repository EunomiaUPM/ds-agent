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
use common_access::registered_dataset;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_gnap::grant_request::access::{AccessType, ResourceAccess};
use ymir_oauth::OwnershipTrait;
use ymir_vc::types::{VcRequirement, VcType};

use crate::services::{HasGateKeeper, HasRepo};

/// The datasets the catalog registered with the gate: what a grant can give and what each asks.
#[async_trait]
pub trait DatasetRegistryModule: HasGateKeeper + HasRepo + Send + Sync + 'static {
    /// The registered datasets among those `granted` names by id.
    async fn granted_datasets(
        &self,
        granted: &[ResourceAccess],
    ) -> Outcome<Vec<registered_dataset::Model>> {
        let ids: Vec<String> = granted
            .iter()
            .filter(|e| e.r#type == AccessType::Dataset)
            .filter_map(|e| e.identifier.clone())
            .collect();
        match ids.is_empty() {
            true => Ok(Vec::new()),
            false => self.repo().registered_dataset().get_by_ids(&ids).await,
        }
    }

    /// Leaves exactly `datasets` registered, as the catalog publishes them.
    #[tracing::instrument(level = "info", skip_all, err, fields(datasets = datasets.len()))]
    async fn register_datasets(&self, datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        self.repo().registered_dataset().replace_all(datasets).await
    }

    /// Inserts or updates a changed subset of published datasets in auth's registry.
    #[tracing::instrument(level = "info", skip_all, err, fields(datasets = datasets.len()))]
    async fn upsert_datasets(&self, datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        self.repo()
            .registered_dataset()
            .upsert_datasets(datasets)
            .await
    }

    /// Removes `ids` from auth's dataset registry without touching unrelated rows.
    #[tracing::instrument(level = "info", skip_all, err, fields(ids = ids.len()))]
    async fn unregister_datasets(&self, ids: &[String]) -> Outcome<()> {
        self.repo().registered_dataset().delete_datasets(ids).await
    }

    /// The credentials `access` asks for: the base, plus what each registered dataset asked by id
    /// adds. By `locations` only the base: each dataset is then granted if covered.
    async fn required_vcs(&self, access: &[ResourceAccess]) -> Outcome<Vec<VcRequirement>> {
        let ids: Vec<String> = access
            .iter()
            .filter(|e| e.r#type == AccessType::Dataset)
            .filter_map(|e| e.identifier.clone())
            .collect();
        let extras: Vec<VcType> = match ids.is_empty() {
            true => Vec::new(),
            false => self
                .repo()
                .registered_dataset()
                .get_by_ids(&ids)
                .await?
                .into_iter()
                .flat_map(|d| d.requirements)
                .collect(),
        };
        Ok(self.gatekeeper().required_vcs(&extras))
    }
}

/// Whether `user` sees `dataset` inside the connector, by its owner.
pub fn sees_dataset(user: &UserInfo, dataset: &registered_dataset::Model) -> bool {
    user.sees_record(
        &dataset.owner_user_id,
        &dataset.owner_role,
        &dataset.owner_visibility,
    )
}
