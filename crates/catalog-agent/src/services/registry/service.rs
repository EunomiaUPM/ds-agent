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
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <https://www.gnu.org/licenses/>.
 */

//! The registry sync over the closures and the auth ports, and the delivery of the outbox.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use common::config::services::traits::CatalogConfigTrait;
use common::config::types::traits::MinKnownConfigTrait;
use urn::Urn;
use ymir_config::types::HostType;
use ymir_core::errors::{Errors, Outcome};
use ymir_data::entities::shared::registered_dataset::Model as RegisteredDataset;
use ymir_oauth::OwnerScope;
use ymir_vc::VcType;

use crate::entities::auth_projection::AuthProjection;
use crate::entities::resource::CatalogResource;
use crate::entities::resource_kind::ResourceKind;
use crate::services::registry::RegistryServiceTrait;
use crate::setup::context::AppContext;

pub struct RegistryService {
    ctx: Arc<AppContext>,
}

impl RegistryService {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// Where peers ask for the datasets: `<DSP base>/catalog/datasets`.
    fn location(&self) -> String {
        format!(
            "{}{}/datasets",
            self.ctx.config.contracts().get_host(HostType::Http),
            common::dsp_common::paths::CATALOG
        )
    }

    fn to_registered(
        resource: &CatalogResource,
        location: &str,
        requirements: &[String],
        now: DateTime<Utc>,
    ) -> Option<RegisteredDataset> {
        if resource.kind() != ResourceKind::Dataset || resource.is_draft() {
            return None;
        }
        let owner = resource.owner();
        Some(RegisteredDataset {
            id: resource.id().to_string(),
            catalog_id: resource.catalog_id()?.to_string(),
            location: location.to_string(),
            requirements: requirements
                .iter()
                .map(|r| VcType::from_str(r).unwrap_or_else(|never| match never {}))
                .collect(),
            owner_user_id: owner.user_id.clone(),
            owner_role: owner.role.clone(),
            owner_visibility: owner.visibility.clone(),
            updated_at: now,
        })
    }

    /// The requirements last projected for each dataset of \`resources\`.
    async fn requirements(
        &self,
        resources: &[&CatalogResource],
    ) -> Outcome<HashMap<String, Vec<String>>> {
        let ids: Vec<String> = resources.iter().map(|r| r.id().to_string()).collect();
        self.ctx.repos.auth_outbox_repo().requirements(&ids).await
    }

    /// Rows for the publishable datasets of \`resources\`, with their projected requirements.
    async fn rows(&self, resources: &[&CatalogResource]) -> Outcome<Vec<RegisteredDataset>> {
        let location = self.location();
        let requirements = self.requirements(resources).await?;
        let now = Utc::now();
        Ok(resources
            .iter()
            .filter_map(|r| {
                let wanted = requirements.get(&r.id().to_string()).map(Vec::as_slice);
                Self::to_registered(r, &location, wanted.unwrap_or_default(), now)
            })
            .collect())
    }

    /// When to retry after \`attempts\` failures: 30 s doubling, at most an hour.
    fn backoff(attempts: i32) -> TimeDelta {
        let seconds = 30_i64.saturating_mul(1 << attempts.clamp(0, 7));
        TimeDelta::seconds(seconds.min(3600))
    }

    /// Delivers one projection: the dataset's row with these requirements, if still published.
    async fn send(&self, projection: &AuthProjection) -> Outcome<()> {
        let id = Urn::from_str(&projection.resource_id)
            .map_err(|e| Errors::parse(format!("outbox resource id: {e}")))?;
        let resource = self
            .ctx
            .repos
            .resource_repo()
            .get_by_id(&OwnerScope::All, &id)
            .await?;
        let row = resource.as_ref().and_then(|r| {
            Self::to_registered(r, &self.location(), &projection.requirements, Utc::now())
        });
        match row {
            Some(row) => {
                self.ctx
                    .ports
                    .auth
                    .registry
                    .upsert_datasets(vec![row])
                    .await
            }
            None => Ok(()),
        }
    }

    async fn log_if_err(result: Outcome<()>, context: &str) {
        if let Err(error) = result {
            tracing::warn!(%error, "{context}");
        }
    }
}

#[async_trait::async_trait]
impl RegistryServiceTrait for RegistryService {
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn sync(&self) -> Outcome<()> {
        let (_, set) = self.ctx.closures().main_catalog(&OwnerScope::All).await?;
        let published = set.published();
        let datasets = self.rows(&published.iter().collect::<Vec<_>>()).await?;
        self.ctx.ports.auth.registry.sync_datasets(datasets).await
    }

    async fn resync(&self) {
        Self::log_if_err(self.sync().await, "datasets not registered with auth").await;
    }

    async fn sync_saved(&self, resource: &CatalogResource) {
        if resource.kind() != ResourceKind::Dataset {
            return;
        }
        if resource.is_draft() {
            Self::log_if_err(
                self.ctx
                    .ports
                    .auth
                    .registry
                    .unregister_datasets(vec![resource.id().to_string()])
                    .await,
                "dataset not unregistered from auth",
            )
            .await;
            return;
        }
        let rows = match self.rows(&[resource]).await {
            Ok(rows) if !rows.is_empty() => rows,
            Ok(_) => return,
            Err(e) => return Self::log_if_err(Err(e), "dataset not registered with auth").await,
        };
        Self::log_if_err(
            self.ctx.ports.auth.registry.upsert_datasets(rows).await,
            "dataset not registered with auth",
        )
        .await;
    }

    async fn sync_deleted(&self, resource: &CatalogResource) {
        match resource.kind() {
            ResourceKind::Dataset => {
                Self::log_if_err(
                    self.ctx
                        .ports
                        .auth
                        .registry
                        .unregister_datasets(vec![resource.id().to_string()])
                        .await,
                    "dataset not unregistered from auth",
                )
                .await;
            }
            ResourceKind::Catalog => self.resync().await,
            _ => {}
        }
    }

    async fn sync_imported(&self, resources: &[CatalogResource]) {
        let datasets: Vec<&CatalogResource> = resources
            .iter()
            .filter(|resource| resource.kind() == ResourceKind::Dataset)
            .collect();
        let remove: Vec<String> = datasets
            .iter()
            .filter(|r| r.is_draft())
            .map(|r| r.id().to_string())
            .collect();
        let upsert = match self.rows(&datasets).await {
            Ok(rows) => rows,
            Err(e) => {
                Self::log_if_err(Err(e), "imported datasets not registered with auth").await;
                Vec::new()
            }
        };
        if !upsert.is_empty() {
            Self::log_if_err(
                self.ctx.ports.auth.registry.upsert_datasets(upsert).await,
                "imported datasets not registered with auth",
            )
            .await;
        }
        if !remove.is_empty() {
            Self::log_if_err(
                self.ctx
                    .ports
                    .auth
                    .registry
                    .unregister_datasets(remove)
                    .await,
                "drafted imported datasets not unregistered from auth",
            )
            .await;
        }
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn project(&self, resource: &CatalogResource) -> Outcome<()> {
        let datasets = if resource.kind() == ResourceKind::Dataset {
            vec![resource.clone()]
        } else {
            let (_, set) = self.ctx.closures().main_catalog(&OwnerScope::All).await?;
            set.published()
                .iter()
                .filter(|r| r.kind() == ResourceKind::Dataset)
                .cloned()
                .collect()
        };
        let outbox = self.ctx.repos.auth_outbox_repo();
        for dataset in &datasets {
            let chain = self.ctx.governance().chain(dataset).await?;
            let requirements = AuthProjection::requirements_of(&chain);
            outbox
                .enqueue(dataset.id().as_str(), &requirements)
                .await?;
        }
        Ok(())
    }

    async fn deliver(&self, limit: u64) -> Outcome<usize> {
        let outbox = self.ctx.repos.auth_outbox_repo();
        let due = outbox.due(Utc::now(), limit).await?;
        for projection in &due {
            match self.send(projection).await {
                Ok(()) => {
                    outbox
                        .delivered(&projection.resource_id, projection.version)
                        .await?
                }
                Err(e) => {
                    tracing::warn!(resource = %projection.resource_id, error = %e, "projection not delivered to auth");
                    let next = Utc::now() + Self::backoff(projection.attempts);
                    outbox
                        .failed(&projection.resource_id, projection.version, next)
                        .await?;
                }
            }
        }
        Ok(due.len())
    }
}
