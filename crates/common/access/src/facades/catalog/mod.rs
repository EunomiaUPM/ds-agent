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

//! The catalog agent's published contract: what other agents and the connector read from it.

/// Needs the eunomia RDF profile: only with the `catalog-remote` feature.
#[cfg(feature = "catalog-remote")]
pub mod remote;
pub mod views;

use async_trait::async_trait;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

pub use views::{Capability, CatalogDataset, CatalogDistribution, CatalogGovernance, CatalogOffer};

/// Datasets, distributions and offers of the catalog. Lookups without a user read whoever owns
/// the record: an agreement or an offer shown to a peer already fixed it.
#[mockall::automock]
#[async_trait]
pub trait CatalogFacadeTrait: Send + Sync {
    async fn get_dataset(&self, dataset_id: &Urn) -> Outcome<CatalogDataset>;

    /// The dataset's distribution in `format` (`dct:format`).
    async fn get_distribution_by_format(
        &self,
        dataset_id: &Urn,
        format: &str,
    ) -> Outcome<CatalogDistribution>;

    /// Every distribution of the dataset.
    async fn get_distributions(&self, dataset_id: &Urn) -> Outcome<Vec<CatalogDistribution>>;

    /// A distribution `user` sees; a missing-resource error otherwise.
    async fn get_distribution(
        &self,
        user: &UserInfo,
        distribution_id: &Urn,
    ) -> Outcome<CatalogDistribution>;

    /// An offer as its dataset publishes it, with the clauses of the catalogs above; `dataset`
    /// says where to look for an inherited one. A missing-resource error when none has it or the
    /// dataset is a draft, so a draft is never negotiated.
    async fn get_offer<'a>(
        &self,
        offer_id: &Urn,
        dataset: Option<&'a Urn>,
    ) -> Outcome<CatalogOffer>;

    /// What the governance of `resource`, and of what it hangs from, grants `peer`; the catalog
    /// decides it, so private policies are evaluated in one place.
    async fn governance(&self, resource: &Urn, peer: &str) -> Outcome<CatalogGovernance>;
}

#[cfg(all(test, feature = "catalog-remote"))]
mod tests;
