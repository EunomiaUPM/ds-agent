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

//! Agreement agent as a composable module: its service, facade, routes and expiry monitor.

use std::sync::Arc;

use common_access::facades::agreement::AgreementFacadeTrait;
use common_access::facades::agreement::notices::{
    AgreementNoticesTrait, NoAgreementNotices, RedisAgreementNotices,
};
use common_web::public_refs::PublicResolverTrait;
use events::EventSinkTrait;
use policy_api::AgreementLimits;
use policy_api::services::compiler::PolicyCompilerTrait;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_store::{PolicyGroupCacheBuilder, PolicyStoreFactoryTrait, SeaOrmPolicyStoreFactory};
use sea_orm_migration::MigrationTrait;
use ymir_cache::entity::{CacheBackend, CacheConfig};
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentModuleTrait, BackgroundWorker, RootContext};

use crate::entities::agreement::AgreementValidity;
use crate::facades::{AgreementLocalFacade, AgreementPublicResolver};
use crate::http::agreement::AgreementsRouter;
use crate::services::agreement::AgreementServiceTrait;
use crate::services::agreement::service::AgreementService;
use crate::setup::context::AppContext;
use crate::workers::ExpiryMonitor;

pub struct AgreementModule {
    ctx: Arc<AppContext>,
    service: Arc<dyn AgreementServiceTrait>,
}

impl AgreementModule {
    pub const NAME: &'static str = "agreement-agent";

    /// Notices and L2 compiled-group cache go over Redis when `cache` says so; its credentials
    /// come from the vault.
    pub async fn compose(
        cache: &CacheConfig,
        limits: &AgreementLimits,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        compiler: Arc<dyn PolicyCompilerTrait>,
    ) -> Outcome<Self> {
        let secrets = root.cache_secrets().await;
        let notices: Arc<dyn AgreementNoticesTrait> = match cache.backend {
            CacheBackend::Redis => Arc::new(RedisAgreementNotices::open(
                &cache.redis_url(secrets.as_ref()),
            )?),
            _ => Arc::new(NoAgreementNotices),
        };
        let primary = SeaOrmPolicyStoreFactory::new(root.db.clone()).group_store();
        let group_store = PolicyGroupCacheBuilder::wrap(primary, cache, secrets.as_ref()).await?;
        let validity = AgreementValidity::from_limits(limits)?;
        let ctx = AppContext::build(root, events, notices, compiler, validity, group_store);
        let service = Arc::new(AgreementService::new(ctx.clone()));
        Ok(Self { ctx, service })
    }

    /// The context, for a host that scopes it to its own transactions.
    pub fn context(&self) -> Arc<AppContext> {
        self.ctx.clone()
    }

    pub fn service(&self) -> Arc<dyn AgreementServiceTrait> {
        self.service.clone()
    }

    /// Persisted compiled policy group store (with optional L2 cache) for in-process consumers.
    pub fn policy_groups(&self) -> Arc<dyn PolicyGroupStoreTrait> {
        self.ctx.group_store.clone()
    }

    /// The agreement contract for agents sharing the process.
    pub fn facade(&self) -> Arc<dyn AgreementFacadeTrait> {
        Arc::new(AgreementLocalFacade::new(self.service.clone()))
    }

    pub fn public_resolver(&self) -> Arc<dyn PublicResolverTrait> {
        Arc::new(AgreementPublicResolver::new(self.service.clone()))
    }

    /// The management routes; the host mounts them under its own API.
    pub fn router(&self) -> AgreementsRouter {
        AgreementsRouter::new(self.service.clone())
    }

    /// Static, so the hosting agent's migrator can list them.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        crate::data::sea_orm::migrations::get_agreement_agent_migrations()
    }
}

impl AgentModuleTrait for AgreementModule {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        vec![Box::new(ExpiryMonitor::new(self.service.clone()))]
    }
}
