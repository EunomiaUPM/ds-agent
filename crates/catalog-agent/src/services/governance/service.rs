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

//! Governance over the repos and the policy pieces the composition hands the catalog.

use std::collections::HashSet;
use std::sync::Arc;

use chrono::Utc;
use policy_api::compiled::{CacheKey, CompiledPolicy};
use policy_api::entities::{EvalContextBuilder, PeerContext, PolicyPhase};
use policy_api::odrl::OdrlReader;
use policy_api::services::decision::DecisionRequest;
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::oauth::UserInfo;
use ymir_oauth::OwnerScope;

use crate::entities::governance::GovernancePolicy;
use crate::entities::resource::CatalogResource;
use crate::entities::resource_kind::ResourceKind;
use crate::services::governance::GovernanceServiceTrait;
use crate::setup::context::AppContext;

pub struct GovernanceService {
    ctx: Arc<AppContext>,
}

impl GovernanceService {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// The compiled form, cached by resource and version.
    pub async fn compiled(&self, policy: &GovernancePolicy) -> Outcome<Arc<CompiledPolicy>> {
        let key = CacheKey {
            kind: "governance",
            id: policy.resource_id.clone(),
            version: policy.version.to_string(),
        };
        if let Some(compiled) = self.ctx.policy.compiled.get(&key) {
            return Ok(compiled);
        }
        let compiled = Arc::new(self.compile(&policy.document()).await?);
        self.ctx.policy.compiled.insert(key, compiled.clone());
        Ok(compiled)
    }

    async fn compile(&self, document: &Value) -> Outcome<CompiledPolicy> {
        let policy = OdrlReader::read(document).await?;
        self.ctx
            .policy
            .compiler
            .compile(&policy)
            .map_err(|found| found.into_errors())
    }

    /// Whether `peer` may discover what `policies` govern; a policy that cannot be read hides.
    async fn permits(&self, peer: &str, policy: &GovernancePolicy) -> bool {
        let compiled = match self.compiled(policy).await {
            Ok(compiled) => compiled,
            Err(e) => {
                tracing::warn!(resource = %policy.resource_id, error = %e, "governance does not compile");
                return false;
            }
        };
        let mut cx = EvalContextBuilder::new(Utc::now());
        cx.peer(PeerContext {
            id: peer.to_string(),
            dataspace: None,
        });
        let phase = PolicyPhase::CatalogDiscovery;
        let request = DecisionRequest {
            phase,
            action: phase.action().to_string(),
            policies: vec![compiled],
            context: cx.build(),
        };
        self.ctx.policy.pdp.decide(&request).await.is_permit()
    }

    /// The resource, if `user` may act on it: governing it is changing it.
    async fn resource(&self, user: &UserInfo, id: &Urn) -> Outcome<CatalogResource> {
        self.ctx
            .repos
            .resource_repo()
            .get_by_id(&OwnerScope::acting(user), id)
            .await?
            .ok_or_else(|| Errors::missing_resource(id.to_string(), "resource not found"))
    }
}

#[async_trait::async_trait]
impl GovernanceServiceTrait for GovernanceService {
    async fn get(&self, user: &UserInfo, resource: &Urn) -> Outcome<GovernancePolicy> {
        let resource = self.resource(user, resource).await?;
        self.ctx
            .repos
            .governance_repo()
            .get(resource.id().as_ref())
            .await?
            .ok_or_else(|| {
                Errors::missing_resource(resource.id().to_string(), "no governance policy")
            })
    }

    async fn put(
        &self,
        user: &UserInfo,
        resource: &Urn,
        content: &Value,
    ) -> Outcome<GovernancePolicy> {
        let resource = self.resource(user, resource).await?;
        let draft = GovernancePolicy {
            resource_id: resource.id().to_string(),
            content: content.clone(),
            version: 0,
            updated_at: Utc::now(),
        };
        self.compile(&draft.document()).await?;
        let stored = self
            .ctx
            .repos
            .governance_repo()
            .put(&draft.resource_id, content)
            .await?;
        self.ctx.cache.invalidate().await;
        self.ctx.registry().project(&resource).await?;
        Ok(stored)
    }

    async fn delete(&self, user: &UserInfo, resource: &Urn) -> Outcome<()> {
        let resource = self.resource(user, resource).await?;
        if !self
            .ctx
            .repos
            .governance_repo()
            .delete(resource.id().as_ref())
            .await?
        {
            return Err(Errors::missing_resource(
                resource.id().to_string(),
                "no governance policy",
            ));
        }
        self.ctx.cache.invalidate().await;
        self.ctx.registry().project(&resource).await
    }

    async fn chain(&self, resource: &CatalogResource) -> Outcome<Vec<GovernancePolicy>> {
        let repo = self.ctx.repos.resource_repo();
        let mut ids = vec![resource.id().to_string()];
        let mut parent = resource.parent_id().cloned();
        while let Some(id) = parent {
            ids.push(id.to_string());
            parent = repo
                .get_by_id(&OwnerScope::All, &id)
                .await?
                .and_then(|r| r.parent_id().cloned());
        }
        if !resource.is_main() {
            if let Some(main) = repo.get_main(ResourceKind::Catalog).await? {
                ids.push(main.id().to_string());
            }
        }
        self.ctx.repos.governance_repo().of_resources(&ids).await
    }

    async fn visible(&self, user: &UserInfo, resource: &Urn, peer: &str) -> Outcome<bool> {
        let resource = self.resource(user, resource).await?;
        for policy in self.chain(&resource).await? {
            if !self.permits(peer, &policy).await {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn hidden(&self, peer: &str) -> Outcome<HashSet<String>> {
        let mut hidden = HashSet::new();
        for policy in self.ctx.repos.governance_repo().all().await? {
            if !self.permits(peer, &policy).await {
                hidden.insert(policy.resource_id);
            }
        }
        Ok(hidden)
    }
}
