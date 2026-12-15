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

//! The provider side over the closures, the DSP adapter and the projection cache.

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::Value;
use sha2::{Digest, Sha256};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_oauth::OwnerScope;

use crate::cache::ProjectionKey;
use crate::entities::resource_kind::ResourceKind;
use crate::profiles::dsp::DspProfileAdapter;
use crate::profiles::ProfileAdapterTrait;
use crate::protocols::dsp::services::dsp_catalog::DspCatalogServiceTrait;
use crate::setup::context::AppContext;

pub struct DspCatalogService {
    ctx: Arc<AppContext>,
}

impl DspCatalogService {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// The DSP adapter the composition registered; the plane cannot answer without it.
    fn adapter(&self) -> Outcome<Arc<dyn ProfileAdapterTrait>> {
        self.ctx
            .profiles
            .get(DspProfileAdapter::KEY)
            .ok_or_else(|| Errors::crazy("the DSP profile is not registered"))
    }

    /// Peers that governance hides the same resources from read the same projection.
    fn reader(hidden: &HashSet<String>) -> String {
        if hidden.is_empty() {
            return "published".into();
        }
        let mut ids: Vec<&String> = hidden.iter().collect();
        ids.sort();
        let digest = Sha256::digest(serde_json::to_vec(&ids).unwrap_or_default());
        format!("hidden:{}", &hex::encode(digest)[..16])
    }

    fn not_found(id: &Urn) -> Errors {
        Errors::missing_resource(id.to_string(), "dataset not found")
    }
}

#[async_trait::async_trait]
impl DspCatalogServiceTrait for DspCatalogService {
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn catalog(&self, hidden: &HashSet<String>) -> Outcome<Value> {
        let adapter = self.adapter()?;
        let reader = Self::reader(hidden);
        let (generation, cached) = self
            .ctx
            .cache
            .get_versioned_projection(adapter.key(), "main", &reader)
            .await;
        if let Some(cached) = cached {
            return Ok(cached);
        }
        let key = ProjectionKey::of(adapter.key(), "main", &reader, generation);
        let (main, set) = self.ctx.closures().main_catalog(&OwnerScope::All).await?;
        if hidden.contains(&main.id().to_string()) {
            return Err(Errors::missing_resource(
                main.id().to_string(),
                "catalog not found",
            ));
        }
        let catalog = adapter.project(&set.published().without(hidden), &main)?;
        self.ctx.cache.put_projection(&key, &catalog).await;
        Ok(catalog)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn dataset(&self, id: &Urn, hidden: &HashSet<String>) -> Outcome<Value> {
        let adapter = self.adapter()?;
        let reader = Self::reader(hidden);
        let (generation, cached) = self
            .ctx
            .cache
            .get_versioned_projection(adapter.key(), id.as_ref(), &reader)
            .await;
        if let Some(cached) = cached {
            return Ok(cached);
        }
        let key = ProjectionKey::of(adapter.key(), id.as_ref(), &reader, generation);
        let (root, set) = self
            .ctx
            .closures()
            .resource(&OwnerScope::All, id)
            .await?
            .filter(|(root, _)| root.kind() == ResourceKind::Dataset && root.catalog_id().is_some())
            .ok_or_else(|| Self::not_found(id))?;
        // A draft dataset or one under a draft catalog is hidden as 404.
        let set = set.shared_from(&root).ok_or_else(|| Self::not_found(id))?;
        let dataset = adapter.project(&set.without(hidden), &root)?;
        self.ctx.cache.put_projection(&key, &dataset).await;
        Ok(dataset)
    }
}
