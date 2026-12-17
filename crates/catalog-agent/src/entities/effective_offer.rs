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

//! The offers a dataset really has: its own and those of the catalogs above it, each with the
//! clauses of those catalogs. It is what DSP publishes and what a negotiation is compared with.

use std::collections::HashMap;

use common::dsp_common::odrl::OdrlPolicyInfo;
use urn::{Urn, UrnBuilder};
use uuid::Uuid;
use ymir_core::errors::{Errors, Outcome};

use crate::entities::clauses::CatalogClauses;
use crate::entities::odrl_offer::{CatalogEntityTypes, OdrlOffer};

/// An offer as a dataset has it.
#[derive(Debug, Clone, PartialEq)]
pub struct EffectiveOffer {
    /// On the dataset, with the clauses in its rules; an inherited one has a derived id.
    pub offer: OdrlOffer,
    /// The offer as its owner wrote it.
    pub source: Urn,
    /// The catalog it comes from; none when it is the dataset's own.
    pub inherited_from: Option<Urn>,
    /// The catalogs whose clauses it carries, nearest first.
    pub clauses_from: Vec<String>,
}

impl EffectiveOffer {
    /// The id `offer`, written on a catalog, has in `dataset`: always the same, so a peer can
    /// name it in its request (DSP 8.2.1) and nothing has to be stored.
    pub fn derived_id(offer: &Urn, dataset: &Urn) -> Urn {
        let namespace = Uuid::new_v5(&Uuid::NAMESPACE_URL, offer.to_string().as_bytes());
        let id = Uuid::new_v5(&namespace, dataset.to_string().as_bytes());
        UrnBuilder::new("uuid", &id.to_string())
            .build()
            .expect("a UUID is a valid URN NSS")
    }

    fn of(stored: &OdrlOffer, dataset: &Urn, clauses: &[&CatalogClauses]) -> Outcome<Self> {
        let mut offer = stored.clone();
        let inherited_from = (stored.entity != *dataset).then(|| stored.entity.clone());
        if inherited_from.is_some() {
            offer.id = Self::derived_id(&stored.id, dataset);
            offer.entity = dataset.clone();
            offer.entity_type = CatalogEntityTypes::Dataset.to_string();
        }
        if !clauses.is_empty() {
            let mut rules: OdrlPolicyInfo = serde_json::from_value(stored.odrl_offer.clone())?;
            for clause in clauses {
                clause.content.add_to(&mut rules);
            }
            offer.odrl_offer = serde_json::to_value(rules)?;
        }
        Ok(Self {
            offer,
            source: stored.id.clone(),
            inherited_from,
            clauses_from: clauses.iter().map(|c| c.catalog_id.clone()).collect(),
        })
    }
}

/// What catalogs pass down, by catalog id: their offers and their clauses.
#[derive(Debug, Clone, Default)]
pub struct Inheritance {
    main: Option<String>,
    offers: HashMap<String, Vec<OdrlOffer>>,
    clauses: HashMap<String, CatalogClauses>,
}

impl Inheritance {
    pub fn new(main: Option<String>, offers: Vec<OdrlOffer>, clauses: Vec<CatalogClauses>) -> Self {
        let mut inheritance = Self {
            main,
            ..Self::default()
        };
        for offer in offers {
            inheritance
                .offers
                .entry(offer.entity.to_string())
                .or_default()
                .push(offer);
        }
        for clause in clauses {
            inheritance.set_clauses(clause);
        }
        inheritance
    }

    /// Puts `clauses` in place of those their catalog had, to judge them before they are stored.
    pub fn set_clauses(&mut self, clauses: CatalogClauses) {
        self.clauses.insert(clauses.catalog_id.clone(), clauses);
    }

    /// `catalog` and the main one: what hangs from `catalog` inherits from both, nearest first.
    pub fn above<'a>(&'a self, catalog: &'a str) -> Vec<&'a str> {
        let mut above = vec![catalog];
        above.extend(self.main.as_deref().filter(|main| *main != catalog));
        above
    }

    fn clauses_above(&self, catalog: &str) -> Vec<&CatalogClauses> {
        self.above(catalog)
            .into_iter()
            .filter_map(|id| self.clauses.get(id))
            .collect()
    }

    /// The offers written on `catalog` or above it.
    pub fn offers_above(&self, catalog: &str) -> Vec<&OdrlOffer> {
        self.above(catalog)
            .into_iter()
            .filter_map(|id| self.offers.get(id))
            .flatten()
            .collect()
    }

    /// `stored` as `dataset`, in `catalog`, has it.
    pub fn apply(
        &self,
        stored: &OdrlOffer,
        dataset: &Urn,
        catalog: &str,
    ) -> Outcome<EffectiveOffer> {
        EffectiveOffer::of(stored, dataset, &self.clauses_above(catalog))
            .map_err(|e| Errors::crazy(format!("offer {} cannot be read: {e}", stored.id)))
    }

    /// Every offer of `dataset`, in `catalog`: its `own` ones first, then the inherited.
    pub fn effective<'a>(
        &'a self,
        own: impl IntoIterator<Item = &'a OdrlOffer>,
        dataset: &Urn,
        catalog: &str,
    ) -> Outcome<Vec<EffectiveOffer>> {
        own.into_iter()
            .chain(self.offers_above(catalog))
            .map(|stored| self.apply(stored, dataset, catalog))
            .collect()
    }
}
