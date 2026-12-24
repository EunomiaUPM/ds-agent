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

//! A small catalog tree served by mocked repositories: main catalog 1 with dataset 3, catalog 5
//! with dataset 6, plus the offers and clauses each test writes on them.

use catalog_agent::data::repo::clauses::MockClauseRepoTrait;
use catalog_agent::data::repo::odrl_offer::MockOdrlOfferRepoTrait;
use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::clauses::{CatalogClauses, ClauseRules};
use catalog_agent::entities::odrl_offer::OdrlOffer;
use catalog_agent::entities::resource::CatalogResource;
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::entities::vocab::Vocab;
use serde_json::{json, Value};

use crate::support::builders::{catalog, dataset, id, main_catalog, offer, urn};
use crate::support::context::TestContext;

pub struct Tree {
    resources: Vec<CatalogResource>,
    offers: Vec<OdrlOffer>,
    clauses: Vec<CatalogClauses>,
}

/// `participant eq who`, as clauses write it.
pub fn only(who: &str) -> Value {
    json!({"leftOperand": "eunomia:participant", "operator": "eq", "rightOperand": who})
}

pub fn clauses(n: u32, content: Value) -> CatalogClauses {
    CatalogClauses {
        catalog_id: id(ResourceKind::Catalog, n),
        content: serde_json::from_value::<ClauseRules>(content).unwrap(),
        version: 1,
        updated_at: chrono::Utc::now(),
    }
}

impl Tree {
    pub fn new() -> Self {
        Self {
            resources: vec![main_catalog(1), catalog(5), dataset(3, 1), dataset(6, 5)],
            offers: Vec::new(),
            clauses: Vec::new(),
        }
    }

    pub fn with(mut self, resource: CatalogResource) -> Self {
        self.resources.retain(|r| r.id() != resource.id());
        self.resources.push(resource);
        self
    }

    /// Offer `n` permitting `use` under `constraints`, on a catalog or a dataset.
    pub fn offer(mut self, n: u32, kind: ResourceKind, on: u32, constraints: &[Value]) -> Self {
        let mut written = offer(n, &urn(kind, on));
        written.entity_type = kind.term().to_string();
        if !constraints.is_empty() {
            written.odrl_offer["permission"][0]["constraint"] = json!(constraints);
        }
        self.offers.push(written);
        self
    }

    pub fn clauses(mut self, on: u32, content: Value) -> Self {
        self.clauses.push(clauses(on, content));
        self
    }

    /// The repositories over the tree, for a test that still adds its expectations.
    pub fn repos(
        self,
    ) -> (
        MockResourceRepoTrait,
        MockOdrlOfferRepoTrait,
        MockClauseRepoTrait,
    ) {
        let mut resources = MockResourceRepoTrait::new();
        resources
            .expect_get_main()
            .returning(|kind| Ok((kind == ResourceKind::Catalog).then(|| main_catalog(1))));
        let held = self.resources.clone();
        resources
            .expect_get_by_id()
            .returning(move |_, id| Ok(held.iter().find(|r| r.id() == id).cloned()));
        let held = self.resources.clone();
        resources.expect_get_all().returning(move |_, filter| {
            Ok(held
                .iter()
                .filter(|r| Some(r.kind()) == filter.kind)
                .cloned()
                .collect())
        });
        let held = self.resources.clone();
        resources
            .expect_get_distribution_by_format()
            .returning(move |_, dataset, format| {
                Ok(held
                    .iter()
                    .filter(|r| r.dataset_id() == Some(dataset))
                    .find(|r| {
                        let written = r.description().first_value(Vocab::DCT_FORMAT);
                        written.as_deref() == Some(format)
                    })
                    .cloned())
            });
        let held = self.resources;
        resources
            .expect_get_children()
            .returning(move |_, kind, parents| {
                Ok(held
                    .iter()
                    .filter(|r| kind.is_none_or(|k| k == r.kind()))
                    .filter(|r| r.parent_id().is_some_and(|p| parents.contains(p)))
                    .cloned()
                    .collect())
            });
        let mut offers = MockOdrlOfferRepoTrait::new();
        let held = self.offers.clone();
        offers
            .expect_get_by_id()
            .returning(move |_, id| Ok(held.iter().find(|o| o.id == *id).cloned()));
        let held = self.offers;
        offers.expect_get_by_entities().returning(move |_, on| {
            Ok(held
                .iter()
                .filter(|o| on.contains(&o.entity))
                .cloned()
                .collect())
        });
        let mut clauses = MockClauseRepoTrait::new();
        let held = self.clauses;
        clauses.expect_of_catalogs().returning(move |ids| {
            Ok(held
                .iter()
                .filter(|c| ids.contains(&c.catalog_id))
                .cloned()
                .collect())
        });
        (resources, offers, clauses)
    }

    /// A context over the tree, ready for the doubles the test adds.
    pub fn context(self) -> TestContext {
        let (resources, offers, clauses) = self.repos();
        TestContext::new()
            .resource_repo(resources)
            .offer_repo(offers)
            .clause_repo(clauses)
    }
}
