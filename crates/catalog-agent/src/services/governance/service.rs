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

//! Governance over the repos and the policy pieces the composition hands the catalog: each
//! capability is decided over the resource's chain. With `catalog.governance.default: closed`
//! the main catalog without a policy grants nothing, so only what a policy grants is reachable.

use std::collections::HashSet;
use std::str::FromStr;
use std::sync::Arc;

use crate::config::GovernanceDefault;
use catalog_api::{Capability, CatalogGovernance};
use chrono::Utc;
use common_validation::{Violation, Violations};
use policy_api::compiled::{CacheKey, CompiledGovernance};
use policy_api::entities::codes::PolicyCodes;
use policy_api::entities::{EvalContext, EvalContextBuilder, PeerContext};
use policy_api::odrl::OdrlReader;
use policy_api::services::governance::GovernanceGateTrait;
use serde_json::Value;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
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
    pub async fn compiled(&self, policy: &GovernancePolicy) -> Outcome<Arc<CompiledGovernance>> {
        let key = CacheKey {
            kind: "governance",
            id: policy.resource_id.clone(),
            version: policy.version.to_string(),
        };
        if let Some(compiled) = self.ctx.policy.governance.get(&key) {
            return Ok(compiled);
        }
        let compiled = Arc::new(
            self.compile(&policy.resource_id, &policy.document())
                .await?,
        );
        self.ctx.policy.governance.insert(key, compiled.clone());
        Ok(compiled)
    }

    async fn compile(&self, resource: &str, document: &Value) -> Outcome<CompiledGovernance> {
        let policy = OdrlReader::read(document).await?;
        self.ctx
            .policy
            .compiler
            .governance(resource, &policy)
            .map_err(|found| found.into_errors())
    }

    /// The main catalog's id when the connector is closed and that catalog has no policy: then
    /// nothing is granted anywhere.
    async fn closed_root(&self) -> Outcome<Option<String>> {
        if self.ctx.config.governance().default == GovernanceDefault::Open {
            return Ok(None);
        }
        let Some(main) = self
            .ctx
            .repos
            .resource_repo()
            .get_main(ResourceKind::Catalog)
            .await?
        else {
            return Ok(None);
        };
        let id = main.id().to_string();
        let governed = self.ctx.repos.governance_repo().get(&id).await?.is_some();
        Ok((!governed).then_some(id))
    }

    /// What governance knows of `peer`: who it is and the credentials it holds now.
    async fn context(&self, peer: &str) -> EvalContext {
        let mut cx = EvalContextBuilder::new(Utc::now());
        cx.peer(PeerContext {
            id: peer.to_string(),
            dataspace: None,
        });
        self.ctx.policy.credentials.fill(&mut cx).await;
        cx.build()
    }

    /// Each capability every policy of `chain` grants in `context`; a policy that cannot be read
    /// grants nothing.
    async fn decide(&self, chain: &[GovernancePolicy], context: &EvalContext) -> CatalogGovernance {
        let mut compiled = Vec::new();
        let mut reasons = Vec::new();
        for policy in chain {
            match self.compiled(policy).await {
                Ok(c) => compiled.push(c),
                Err(e) => {
                    tracing::warn!(resource = %policy.resource_id, error = %e, "governance does not compile");
                    reasons.push(format!(
                        "governance of {} does not compile",
                        policy.resource_id
                    ));
                }
            }
        }
        if !reasons.is_empty() {
            return CatalogGovernance {
                capabilities: Vec::new(),
                reasons,
            };
        }
        let mut capabilities = Vec::new();
        for capability in Capability::ALL {
            let request = CompiledGovernance::request(&compiled, capability, context.clone());
            let decision = self.ctx.policy.pdp.decide(&request).await;
            if decision.is_permit() {
                capabilities.push(capability);
            } else {
                reasons.extend(
                    decision
                        .reasons
                        .into_iter()
                        .map(|r| format!("{}: {}", capability.key(), r.message)),
                );
            }
        }
        CatalogGovernance {
            capabilities,
            reasons,
        }
    }

    fn not_allowed(kind: ResourceKind) -> Errors {
        let name = PolicyCodes::name(PolicyCodes::POLICY_TARGET_NOT_ALLOWED).unwrap_or_default();
        Violations::one(Violation::new(
            "target",
            PolicyCodes::POLICY_TARGET_NOT_ALLOWED,
            format!(
                "{name}: a {} follows the governance of its dataset or catalog",
                kind.term()
            ),
        ))
        .into_errors()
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
        if !matches!(
            resource.kind(),
            ResourceKind::Catalog | ResourceKind::Dataset
        ) {
            return Err(Self::not_allowed(resource.kind()));
        }
        let draft = GovernancePolicy {
            resource_id: resource.id().to_string(),
            content: content.clone(),
            version: 0,
            updated_at: Utc::now(),
        };
        self.compile(&draft.resource_id, &draft.document()).await?;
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

    async fn grants(
        &self,
        user: &UserInfo,
        resource: &Urn,
        peer: &str,
    ) -> Outcome<CatalogGovernance> {
        let repo = self.ctx.repos.resource_repo();
        let scope = OwnerScope::acting(user);
        let found = match repo.get_by_id(&scope, resource).await? {
            Some(found) => Some(found),
            None if scope == OwnerScope::All => repo.get_main(ResourceKind::Catalog).await?,
            None => {
                return Err(Errors::missing_resource(
                    resource.to_string(),
                    "resource not found",
                ))
            }
        };
        match found {
            Some(resource) => self.grants_of(&resource, peer).await,
            None => Ok(CatalogGovernance::open()),
        }
    }

    async fn grants_of(
        &self,
        resource: &CatalogResource,
        peer: &str,
    ) -> Outcome<CatalogGovernance> {
        if let Some(root) = self.closed_root().await? {
            return Ok(CatalogGovernance {
                capabilities: Vec::new(),
                reasons: vec![format!(
                    "the connector is closed and the main catalog {root} grants nothing"
                )],
            });
        }
        let chain = self.chain(resource).await?;
        if chain.is_empty() {
            return Ok(CatalogGovernance::open());
        }
        Ok(self.decide(&chain, &self.context(peer).await).await)
    }

    async fn hidden(&self, peer: &str) -> Outcome<HashSet<String>> {
        let mut hidden = HashSet::new();
        let policies = self.ctx.repos.governance_repo().all().await?;
        let context = self.context(peer).await;
        for policy in policies {
            let resource_id = policy.resource_id.clone();
            if !self
                .decide(std::slice::from_ref(&policy), &context)
                .await
                .grants(Capability::Discover)
            {
                hidden.insert(resource_id);
            }
        }
        if let Some(root) = self.closed_root().await? {
            hidden.insert(root);
        }
        Ok(hidden)
    }
}

/// The catalog's own gate: the checkpoints of its flows ask it in-process.
#[async_trait::async_trait]
impl GovernanceGateTrait for GovernanceService {
    async fn grants(&self, resource: &str, peer: &str) -> Outcome<CatalogGovernance> {
        let id = Urn::from_str(resource)
            .map_err(|_| Errors::parse(format!("{resource} is not a URN")))?;
        GovernanceServiceTrait::grants(self, &UserInfo::system(), &id, peer).await
    }
}
