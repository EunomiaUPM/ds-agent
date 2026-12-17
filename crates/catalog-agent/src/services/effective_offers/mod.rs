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

//! The offers each dataset really has, computed on read from its own, those of the catalogs above
//! it and the clauses those catalogs add.

pub mod service;

use urn::Urn;
use ymir_core::errors::Outcome;

use crate::entities::clauses::CatalogClauses;
use crate::entities::effective_offer::{EffectiveOffer, Inheritance};
use crate::entities::odrl_offer::OdrlOffer;
use crate::entities::resource::CatalogResource;

#[mockall::automock]
#[async_trait::async_trait]
pub trait EffectiveOffersServiceTrait: Send + Sync {
    /// The offers and clauses of `catalogs` and of the main catalog, whoever owns them.
    async fn inheritance(&self, catalogs: &[Urn]) -> Outcome<Inheritance>;
    /// Every offer of the dataset, its own ones first.
    async fn of_dataset(&self, dataset: &CatalogResource) -> Outcome<Vec<EffectiveOffer>>;
    /// The offer a peer names by `id`, as its dataset has it; `dataset` tells where to look for
    /// an inherited one. A missing-resource error when no published dataset has it.
    async fn published<'a>(&self, id: &Urn, dataset: Option<&'a Urn>) -> Outcome<EffectiveOffer>;
    /// Refuses `offer`, to be stored on `target`, if the clauses above or below break it.
    async fn admits_offer(&self, offer: &OdrlOffer, target: &CatalogResource) -> Outcome<()>;
    /// Refuses `clauses` if they break an offer below their catalog, naming each one.
    async fn admits_clauses(&self, clauses: &CatalogClauses) -> Outcome<()>;
}
