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

//! The policies of a resource as the management API returns them.

use serde::Serialize;

use crate::entities::clauses::CatalogClauses;
use crate::entities::effective_offer::EffectiveOffer;
use crate::entities::governance::GovernancePolicy;
use crate::entities::resource::CatalogResource;
use crate::services::odrl_policies::views::OdrlPolicyView;

/// The resource a policy is written on.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OriginView {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Whether it comes down from a catalog above, which is the only place to change it.
    pub inherited: bool,
}

impl OriginView {
    pub fn assemble(origin: &CatalogResource, seen_from: &CatalogResource) -> Self {
        Self {
            id: origin.id().to_string(),
            title: origin.title(),
            inherited: origin.id() != seen_from.id(),
        }
    }
}

/// A policy with the resource it is written on.
#[derive(Debug, Clone, Serialize)]
pub struct OriginatedView<T> {
    pub origin: OriginView,
    pub policy: T,
}

/// An offer as the dataset publishes it over DSP.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveOfferView {
    #[serde(flatten)]
    pub offer: OdrlPolicyView,
    /// The stored offer it comes from; its own id unless it is inherited.
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inherited_from: Option<String>,
    /// The catalogs whose clauses it carries, nearest first.
    pub clauses_from: Vec<String>,
}

impl EffectiveOfferView {
    pub fn assemble(effective: EffectiveOffer) -> Self {
        Self {
            offer: OdrlPolicyView::assemble(effective.offer),
            source: effective.source.to_string(),
            inherited_from: effective.inherited_from.map(|c| c.to_string()),
            clauses_from: effective.clauses_from,
        }
    }
}

/// Both families of policies over a resource, its own first.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourcePoliciesView {
    pub resource: String,
    /// Absent when the caller may not change the resource: governance is never shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub governance: Option<Vec<OriginatedView<GovernancePolicy>>>,
    /// The offers as they are written.
    pub offers: Vec<OriginatedView<OdrlPolicyView>>,
    pub clauses: Vec<OriginatedView<CatalogClauses>>,
    /// What a dataset publishes: its own and inherited offers with every clause in their rules.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective: Option<Vec<EffectiveOfferView>>,
}

/// A dataset that inherits from a catalog.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DependentView {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_id: Option<String>,
}

impl DependentView {
    pub fn assemble(dataset: CatalogResource) -> Self {
        Self {
            id: dataset.id().to_string(),
            title: dataset.title(),
            catalog_id: dataset.catalog_id().map(ToString::to_string),
        }
    }
}
