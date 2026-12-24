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

//! The catalog contract over the catalog agent's management API.

use std::sync::Arc;

use async_trait::async_trait;
use urn::Urn;
use ymir_core::config::address::ApiAddress;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_http::extract::PathId;
use ymir_http::routes::fill;
use ymir_vault::VaultTrait;

use common_dsp::odrl::OdrlPolicyInfo;
use common_dsp::routes::catalog::{datasets, distributions, entity, governance, odrl_policies};
use common_rdf::eunomia::EunomiaProfile;
use serde_json::Value;
use ymir_core::types::JsonLd;

use crate::facades::catalog::{
    CatalogDataset, CatalogDistribution, CatalogFacadeTrait, CatalogGovernance, CatalogOffer,
};
use crate::AgentClient;

/// Reads the catalog agent's API. Calls carry no user token yet, as for the auth facades.
/// Datasets and distributions come as JSON-LD in the eunomia catalog context and are read through
/// RDF; offers come as ODRL JSON-LD and are handed over without their context, as stored.
pub struct CatalogRemoteFacade {
    client: AgentClient,
}

impl CatalogRemoteFacade {
    /// Path segment the catalog agent mounts its API under.
    const SERVICE: &'static str = "/catalog-agent";
    const DCT: &'static str = "http://purl.org/dc/terms/";
    const DCAT: &'static str = "http://www.w3.org/ns/dcat#";
    const PUBLICATION_STATE: &'static str = "https://w3id.org/eunomia/v1/publicationState";

    pub fn new(catalog: &ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self {
            client: AgentClient::new(catalog, Self::SERVICE, vault),
        }
    }

    /// `route` of the routes under `prefix`, for `id`.
    fn path(prefix: &str, route: &str, id: &Urn) -> String {
        format!("{prefix}{}", fill(route, id.as_str()))
    }

    /// The nodes of the document at `path`, expanded.
    async fn nodes(&self, path: &str) -> Outcome<Vec<Value>> {
        let document: Value = self.client.get(path).await?;
        let expansion = EunomiaProfile::shared().expand(&document).await?;
        Ok(expansion.expanded.as_array().cloned().unwrap_or_default())
    }

    /// The resource document at `path`, expanded: its one node.
    async fn node(&self, path: &str) -> Outcome<Value> {
        self.nodes(path)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| Errors::missing_resource(path, "the catalog answered an empty document"))
    }

    /// The first value of `predicate`, IRI or literal.
    fn first(node: &Value, predicate: &str) -> Option<String> {
        let value = node.get(predicate)?.as_array()?.first()?;
        value
            .get("@id")
            .or_else(|| value.get("@value"))
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    /// The parent a reverse membership link names.
    fn parent(node: &Value, membership: &str) -> String {
        node.get("@reverse")
            .and_then(|r| r.get(membership))
            .and_then(Value::as_array)
            .and_then(|links| links.first())
            .and_then(|l| l.get("@id"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }

    fn id(node: &Value) -> String {
        node.get("@id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    }

    fn distribution(node: &Value) -> CatalogDistribution {
        CatalogDistribution {
            id: Self::id(node),
            dataset_id: Self::parent(node, &format!("{}distribution", Self::DCAT)),
            dct_format: Self::first(node, &format!("{}format", Self::DCT)),
            dcat_access_service: Self::first(node, &format!("{}accessService", Self::DCAT))
                .unwrap_or_default(),
        }
    }
}

#[async_trait]
impl CatalogFacadeTrait for CatalogRemoteFacade {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "catalog"))]
    async fn get_dataset(&self, dataset_id: &Urn) -> Outcome<CatalogDataset> {
        let path = Self::path(datasets::PREFIX, entity::BY_ID, dataset_id);
        let node = self.node(&path).await?;
        Ok(CatalogDataset {
            id: Self::id(&node),
            catalog_id: Self::parent(&node, &format!("{}dataset", Self::DCAT)),
            dct_title: Self::first(&node, &format!("{}title", Self::DCT)),
            draft: Self::first(&node, Self::PUBLICATION_STATE).as_deref() == Some("draft"),
        })
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "catalog"))]
    async fn get_distribution_by_format(
        &self,
        dataset_id: &Urn,
        format: &str,
    ) -> Outcome<CatalogDistribution> {
        let route = distributions::BY_DATASET_AND_FORMAT;
        let path = fill(
            &Self::path(distributions::PREFIX, route, dataset_id),
            format,
        );
        Ok(Self::distribution(&self.node(&path).await?))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "catalog"))]
    async fn get_distributions(&self, dataset_id: &Urn) -> Outcome<Vec<CatalogDistribution>> {
        let path = Self::path(distributions::PREFIX, distributions::BY_DATASET, dataset_id);
        let nodes = self.nodes(&path).await?;
        Ok(nodes.iter().map(Self::distribution).collect())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "catalog"))]
    async fn get_distribution(
        &self,
        _user: &UserInfo,
        distribution_id: &Urn,
    ) -> Outcome<CatalogDistribution> {
        let path = Self::path(distributions::PREFIX, entity::BY_ID, distribution_id);
        Ok(Self::distribution(&self.node(&path).await?))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "catalog"))]
    async fn get_offer<'a>(
        &self,
        offer_id: &Urn,
        dataset: Option<&'a Urn>,
    ) -> Outcome<CatalogOffer> {
        let mut path = Self::path(odrl_policies::PREFIX, odrl_policies::PUBLISHED, offer_id);
        if let Some(dataset) = dataset {
            path.push_str(&format!("?dataset={dataset}"));
        }
        let mut offer: CatalogOffer = self.client.get(&path).await?;
        offer.odrl_offer = JsonLd::<OdrlPolicyInfo>::untag(offer.odrl_offer)
            .map_err(|reason| Errors::format(BadFormat::Received, reason))?;
        Ok(offer)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "catalog"))]
    async fn governance(&self, resource: &Urn, peer: &str) -> Outcome<CatalogGovernance> {
        let path = Self::path(governance::PREFIX, governance::BY_PEER, resource);
        self.client.get(&fill(&path, &PathId::encode(peer))).await
    }
}
