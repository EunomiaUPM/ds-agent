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

//! Clause service over the repositories; only who may change a catalog may change its clauses.

use std::sync::Arc;

use chrono::Utc;
use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use common::validation::{Violation, Violations};
use policy_api::entities::codes::PolicyCodes;
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_oauth::OwnerScope;

use crate::entities::clauses::{CatalogClauses, ClauseRules};
use crate::entities::resource::CatalogResource;
use crate::entities::resource_kind::ResourceKind;
use crate::services::clauses::ClauseServiceTrait;
use crate::setup::context::AppContext;

pub struct ClauseService {
    ctx: Arc<AppContext>,
}

impl ClauseService {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    async fn catalog(&self, user: &UserInfo, id: &Urn) -> Outcome<CatalogResource> {
        self.ctx
            .repos
            .resource_repo()
            .get_by_id(&OwnerScope::acting(user), id)
            .await?
            .filter(|r| r.kind() == ResourceKind::Catalog)
            .ok_or_else(|| Errors::missing_resource(id.to_string(), "catalog not found"))
    }

    fn malformed(reason: String) -> Errors {
        let name = PolicyCodes::name(PolicyCodes::POLICY_MALFORMED).unwrap_or_default();
        Violations::one(Violation::new(
            "policy",
            PolicyCodes::POLICY_MALFORMED,
            format!("{name}: {reason}"),
        ))
        .into_errors()
    }

    /// The rules of a document, which may carry the ODRL context it was written in.
    fn read(content: &Value) -> Outcome<ClauseRules> {
        let mut content = content.clone();
        if let Some(members) = content.as_object_mut() {
            if let Some(context) = members.remove("@context") {
                if context != ODRL_CONTEXT_URL {
                    return Err(Self::malformed(format!(
                        "clauses are written in {ODRL_CONTEXT_URL}"
                    )));
                }
            }
        }
        let rules: ClauseRules = serde_json::from_value(content)
            .map_err(|e| Self::malformed(format!("not a list of clauses: {e}")))?;
        if let Some(stray) = rules.other.keys().find(|member| !member.contains(':')) {
            return Err(Self::malformed(format!("clauses have no {stray}")));
        }
        if rules.is_empty() {
            return Err(Self::malformed(
                "clauses need a constraint, a prohibition or an obligation; delete them to have none".into(),
            ));
        }
        Ok(rules)
    }

    fn none(catalog: &Urn) -> Errors {
        Errors::missing_resource(catalog.to_string(), "no clauses")
    }
}

#[async_trait::async_trait]
impl ClauseServiceTrait for ClauseService {
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get(&self, user: &UserInfo, catalog: &Urn) -> Outcome<CatalogClauses> {
        let catalog = self.catalog(user, catalog).await?;
        self.ctx
            .repos
            .clause_repo()
            .of_catalogs(&[catalog.id().to_string()])
            .await?
            .pop()
            .ok_or_else(|| Self::none(catalog.id()))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn put(
        &self,
        user: &UserInfo,
        catalog: &Urn,
        content: &Value,
    ) -> Outcome<CatalogClauses> {
        let catalog = self.catalog(user, catalog).await?;
        let draft = CatalogClauses {
            catalog_id: catalog.id().to_string(),
            content: Self::read(content)?,
            version: 0,
            updated_at: Utc::now(),
        };
        self.ctx.effective_offers().admits_clauses(&draft).await?;
        let stored = self
            .ctx
            .repos
            .clause_repo()
            .put(&draft.catalog_id, &draft.content)
            .await?;
        self.ctx.cache.invalidate().await;
        Ok(stored)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn delete(&self, user: &UserInfo, catalog: &Urn) -> Outcome<()> {
        let catalog = self.catalog(user, catalog).await?;
        let repo = self.ctx.repos.clause_repo();
        if !repo.delete(catalog.id().as_ref()).await? {
            return Err(Self::none(catalog.id()));
        }
        self.ctx.cache.invalidate().await;
        Ok(())
    }
}
