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

//! Gathers the policies over a resource from the repositories; it writes nothing.

use std::sync::Arc;

use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::oauth::UserInfo;
use ymir_data::paginated_spec::{Cursor, Page, Paginated, Sort};
use ymir_oauth::OwnerScope;

use crate::entities::filters::ResourceFilter;
use crate::entities::resource::CatalogResource;
use crate::entities::resource_kind::ResourceKind;
use crate::services::odrl_policies::views::OdrlPolicyView;
use crate::services::resource_policies::views::{
    DependentView, EffectiveOfferView, OriginView, OriginatedView, ResourcePoliciesView,
};
use crate::services::resource_policies::ResourcePoliciesServiceTrait;
use crate::setup::context::AppContext;

pub struct ResourcePoliciesService {
    ctx: Arc<AppContext>,
}

impl ResourcePoliciesService {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// A catalog or dataset in `scope`: nothing else carries policies.
    async fn resource(&self, scope: &OwnerScope, id: &Urn) -> Outcome<CatalogResource> {
        self.ctx
            .repos
            .resource_repo()
            .get_by_id(scope, id)
            .await?
            .filter(|r| matches!(r.kind(), ResourceKind::Catalog | ResourceKind::Dataset))
            .ok_or_else(|| Errors::missing_resource(id.to_string(), "catalog or dataset not found"))
    }

    /// The resource and the catalogs above it, nearest first.
    async fn line(&self, resource: &CatalogResource) -> Outcome<Vec<CatalogResource>> {
        let repo = self.ctx.repos.resource_repo();
        let mut line = vec![resource.clone()];
        if let Some(catalog) = resource.catalog_id() {
            line.extend(repo.get_by_id(&OwnerScope::All, catalog).await?);
        }
        if let Some(main) = repo.get_main(ResourceKind::Catalog).await? {
            if !line.iter().any(|r| r.id() == main.id()) {
                line.push(main);
            }
        }
        Ok(line)
    }

    /// `policies` in the order of `line`, each with the resource of it that `on` names.
    fn originated<T>(
        line: &[CatalogResource],
        mut policies: Vec<T>,
        on: impl Fn(&T) -> String,
    ) -> Vec<OriginatedView<T>> {
        let mut originated = Vec::new();
        for origin in line {
            let id = origin.id().to_string();
            let (here, rest): (Vec<T>, Vec<T>) = policies.into_iter().partition(|p| on(p) == id);
            policies = rest;
            originated.extend(here.into_iter().map(|policy| OriginatedView {
                origin: OriginView::assemble(origin, &line[0]),
                policy,
            }));
        }
        originated
    }
}

#[async_trait::async_trait]
impl ResourcePoliciesServiceTrait for ResourcePoliciesService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn of_resource(&self, user: &UserInfo, resource: &Urn) -> Outcome<ResourcePoliciesView> {
        let seen = self.resource(&OwnerScope::seeing(user), resource).await?;
        let governs = self
            .resource(&OwnerScope::acting(user), resource)
            .await
            .is_ok();
        let line = self.line(&seen).await?;
        let urns: Vec<Urn> = line.iter().map(|r| r.id().clone()).collect();
        let ids: Vec<String> = urns.iter().map(ToString::to_string).collect();
        let repos = &self.ctx.repos;
        let governance = match governs {
            true => Some(repos.governance_repo().of_resources(&ids).await?),
            false => None,
        };
        let offers = repos
            .odrl_offer_repo()
            .get_by_entities(&OwnerScope::All, &urns)
            .await?;
        let clauses = repos.clause_repo().of_catalogs(&ids).await?;
        let effective = match seen.kind() {
            ResourceKind::Dataset => Some(
                self.ctx
                    .effective_offers()
                    .of_dataset(&seen)
                    .await?
                    .into_iter()
                    .map(EffectiveOfferView::assemble)
                    .collect(),
            ),
            _ => None,
        };
        Ok(ResourcePoliciesView {
            resource: seen.id().to_string(),
            governance: governance
                .map(|found| Self::originated(&line, found, |p| p.resource_id.clone())),
            offers: Self::originated(
                &line,
                offers.into_iter().map(OdrlPolicyView::assemble).collect(),
                |offer| offer.entity.clone(),
            ),
            clauses: Self::originated(&line, clauses, |c| c.catalog_id.clone()),
            effective,
        })
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn dependents(
        &self,
        user: &UserInfo,
        resource: &Urn,
        page: &Page,
    ) -> Outcome<Paginated<DependentView>> {
        let page = page.clamped();
        let scope = OwnerScope::seeing(user);
        let above = self.resource(&scope, resource).await?;
        if above.kind() != ResourceKind::Catalog {
            return Ok(Paginated::from_page(Vec::new(), &page, Some(0), |_| {
                String::new()
            }));
        }
        let mut below = ResourceFilter::of(ResourceKind::Dataset);
        below.catalog_id = (!above.is_main()).then(|| above.id().to_string());
        let repo = self.ctx.repos.resource_repo();
        let datasets = repo
            .get_page(&scope, &below, &page, &Sort::default())
            .await?;
        let total = repo.count(&OwnerScope::All, &below).await?;
        Ok(Paginated::from_page(datasets, &page, Some(total), |d| {
            Cursor::encode_composite(&d.issued(), d.id().as_ref())
        })
        .map(DependentView::assemble))
    }
}
