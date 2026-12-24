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

//! Effective offers over the repositories; what is computed here is never stored.

use std::collections::HashSet;
use std::str::FromStr;
use std::sync::Arc;

use common_flow::CtxRef;
use common_validation::{Violation, Violations};
use policy_spi::odrl::OdrlReader;
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_oauth::OwnerScope;

use crate::entities::clauses::CatalogClauses;
use crate::entities::effective_offer::{EffectiveOffer, Inheritance};
use crate::entities::filters::ResourceFilter;
use crate::entities::odrl_offer::OdrlOffer;
use crate::entities::resource::CatalogResource;
use crate::entities::resource_kind::ResourceKind;
use crate::services::effective_offers::EffectiveOffersServiceTrait;
use crate::setup::context::AppContext;

pub struct EffectiveOffersService {
    ctx: CtxRef<AppContext>,
}

impl EffectiveOffersService {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            ctx: CtxRef::Root(ctx),
        }
    }

    pub(crate) fn new_scoped(ctx: &Arc<AppContext>) -> Self {
        Self {
            ctx: CtxRef::Scoped(Arc::downgrade(ctx)),
        }
    }

    fn ctx(&self) -> Arc<AppContext> {
        self.ctx.upgrade()
    }

    fn unknown(id: &Urn) -> Errors {
        Errors::missing_resource(id.to_string(), "no published dataset has this offer")
    }

    fn catalog_of(dataset: &CatalogResource) -> String {
        dataset
            .catalog_id()
            .map(ToString::to_string)
            .unwrap_or_default()
    }

    /// Why the offer in `document` cannot be judged; nothing when it compiles.
    async fn problems(&self, document: &Value) -> Outcome<Violations> {
        let policy = OdrlReader::read(document).await?;
        Ok(self
            .ctx()
            .policy
            .compiler
            .compile(&policy)
            .err()
            .unwrap_or_default())
    }

    /// `catalog` and, for the main one, every other: all whose datasets inherit from it.
    async fn reach(&self, catalog: &Urn) -> Outcome<Vec<Urn>> {
        let repo = self.ctx().repos.resource_repo();
        let main = repo.get_main(ResourceKind::Catalog).await?;
        if main.map(|m| m.id() == catalog) != Some(true) {
            return Ok(vec![catalog.clone()]);
        }
        Ok(repo
            .get_all(&OwnerScope::All, &ResourceFilter::of(ResourceKind::Catalog))
            .await?
            .iter()
            .map(|c| c.id().clone())
            .collect())
    }

    /// Every offer as `catalogs` and their datasets hold it: stored offer, dataset and catalog.
    async fn held_by(
        &self,
        catalogs: &[Urn],
        inheritance: &Inheritance,
    ) -> Outcome<Vec<(OdrlOffer, Urn, String)>> {
        let ctx = self.ctx();
        let datasets = ctx
            .repos
            .resource_repo()
            .get_children(&OwnerScope::All, Some(ResourceKind::Dataset), catalogs)
            .await?;
        let ids: Vec<Urn> = datasets.iter().map(|d| d.id().clone()).collect();
        let own = ctx
            .repos
            .odrl_offer_repo()
            .get_by_entities(&OwnerScope::All, &ids)
            .await?;
        let mut held = Vec::new();
        for catalog in catalogs {
            let id = catalog.to_string();
            for offer in inheritance.offers_above(&id) {
                held.push((offer.clone(), catalog.clone(), id.clone()));
            }
        }
        for offer in own {
            if let Some(dataset) = datasets.iter().find(|d| *d.id() == offer.entity) {
                held.push((offer, dataset.id().clone(), Self::catalog_of(dataset)));
            }
        }
        Ok(held)
    }

    /// The published dataset, or none when it does not exist or is a draft.
    async fn dataset(&self, id: &Urn) -> Outcome<Option<CatalogResource>> {
        Ok(self
            .ctx()
            .repos
            .resource_repo()
            .get_by_id(&OwnerScope::All, id)
            .await?
            .filter(|r| r.kind() == ResourceKind::Dataset && !r.is_draft()))
    }

    /// The dataset that inherits a catalog's offer as `id`, when the peer does not say which.
    async fn heir(&self, id: &Urn) -> Outcome<Option<Urn>> {
        let repo = self.ctx().repos.resource_repo();
        let catalogs: Vec<Urn> = repo
            .get_all(&OwnerScope::All, &ResourceFilter::of(ResourceKind::Catalog))
            .await?
            .iter()
            .map(|c| c.id().clone())
            .collect();
        let inheritance = self.inheritance(&catalogs).await?;
        let datasets = repo
            .get_children(&OwnerScope::All, Some(ResourceKind::Dataset), &catalogs)
            .await?;
        Ok(datasets
            .iter()
            .find(|dataset| {
                inheritance
                    .offers_above(&Self::catalog_of(dataset))
                    .iter()
                    .any(|offer| EffectiveOffer::derived_id(&offer.id, dataset.id()) == *id)
            })
            .map(|dataset| dataset.id().clone()))
    }
}

#[async_trait::async_trait]
impl EffectiveOffersServiceTrait for EffectiveOffersService {
    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn inheritance(&self, catalogs: &[Urn]) -> Outcome<Inheritance> {
        let ctx = self.ctx();
        let main = ctx
            .repos
            .resource_repo()
            .get_main(ResourceKind::Catalog)
            .await?
            .map(|m| m.id().clone());
        let mut above: Vec<Urn> = catalogs.to_vec();
        above.extend(main.clone().filter(|id| !catalogs.contains(id)));
        let ids: Vec<String> = above.iter().map(ToString::to_string).collect();
        let offers = ctx
            .repos
            .odrl_offer_repo()
            .get_by_entities(&OwnerScope::All, &above)
            .await?;
        let clauses = ctx.repos.clause_repo().of_catalogs(&ids).await?;
        Ok(Inheritance::new(
            main.map(|id| id.to_string()),
            offers,
            clauses,
        ))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn of_dataset(&self, dataset: &CatalogResource) -> Outcome<Vec<EffectiveOffer>> {
        let own = self
            .ctx()
            .repos
            .odrl_offer_repo()
            .get_by_entities(&OwnerScope::All, std::slice::from_ref(dataset.id()))
            .await?;
        let catalogs: Vec<Urn> = dataset.catalog_id().cloned().into_iter().collect();
        self.inheritance(&catalogs)
            .await?
            .effective(&own, dataset.id(), &Self::catalog_of(dataset))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn published<'a>(&self, id: &Urn, dataset: Option<&'a Urn>) -> Outcome<EffectiveOffer> {
        let stored = self
            .ctx()
            .repos
            .odrl_offer_repo()
            .get_by_id(&OwnerScope::All, id)
            .await?;
        let holder = match (stored, dataset) {
            (Some(offer), _) => Some(offer.entity),
            (None, Some(dataset)) => Some(dataset.clone()),
            (None, None) => self.heir(id).await?,
        };
        let Some(dataset) = (match holder {
            Some(holder) => self.dataset(&holder).await?,
            None => None,
        }) else {
            return Err(Self::unknown(id));
        };
        self.of_dataset(&dataset)
            .await?
            .into_iter()
            .find(|effective| effective.offer.id == *id)
            .ok_or_else(|| Self::unknown(id))
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn admits_offer(&self, offer: &OdrlOffer, target: &CatalogResource) -> Outcome<()> {
        let alone = self.problems(&offer.document()).await?;
        if !alone.is_empty() {
            return Err(alone.into_errors());
        }
        let catalogs = match (target.kind(), target.catalog_id()) {
            (ResourceKind::Catalog, _) => self.reach(target.id()).await?,
            (_, Some(catalog)) => vec![catalog.clone()],
            _ => Vec::new(),
        };
        let inheritance = self.inheritance(&catalogs).await?;
        let mut judged = HashSet::new();
        let mut found = Violations::new();
        for catalog in &catalogs {
            let effective = inheritance.apply(offer, target.id(), catalog.as_ref())?;
            if effective.clauses_from.is_empty() || !judged.insert(effective.clauses_from.clone()) {
                continue;
            }
            for violation in self.problems(&effective.offer.document()).await?.iter() {
                found.push(Violation::new(
                    violation.path.to_string(),
                    violation.code,
                    format!(
                        "{}, with the clauses of {}",
                        violation.message,
                        effective.clauses_from.join(" and ")
                    ),
                ));
            }
        }
        if found.is_empty() {
            Ok(())
        } else {
            Err(found.into_errors())
        }
    }

    #[tracing::instrument(level = "debug", skip_all, err)]
    async fn admits_clauses(&self, clauses: &CatalogClauses) -> Outcome<()> {
        let catalog = Urn::from_str(&clauses.catalog_id)
            .map_err(|_| Errors::parse(format!("{} is not a URN", clauses.catalog_id)))?;
        let problems = self.problems(&clauses.document()?).await?;
        if !problems.is_empty() {
            return Err(problems.into_errors());
        }
        let catalogs = self.reach(&catalog).await?;
        let before = self.inheritance(&catalogs).await?;
        let mut after = before.clone();
        after.set_clauses(clauses.clone());
        let mut broken = HashSet::new();
        let mut found = Violations::new();
        for (offer, holder, above) in self.held_by(&catalogs, &after).await? {
            let problems = self
                .problems(&after.apply(&offer, &holder, &above)?.offer.document())
                .await?;
            // One that was broken already is not these clauses' doing.
            if problems.is_empty()
                || broken.contains(&offer.id)
                || !self
                    .problems(&before.apply(&offer, &holder, &above)?.offer.document())
                    .await?
                    .is_empty()
            {
                continue;
            }
            for violation in problems.iter() {
                found.push(Violation::new(
                    offer.id.to_string(),
                    violation.code,
                    format!(
                        "{} (the offer {} of {} would break)",
                        violation.message, offer.id, offer.entity
                    ),
                ));
            }
            broken.insert(offer.id);
        }
        if found.is_empty() {
            Ok(())
        } else {
            Err(found.into_errors())
        }
    }
}
