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

//! The agreements as a module: their context, their contract and their expiry monitor.

use std::sync::Arc;

use agreement_api::{AgreementFacadeTrait, AgreementNotices};
use common_web::public_refs::PublicResolverTrait;
use common_workers::PeriodicWorker;
use events::EventSinkTrait;
use policy_spi::services::group_store::PolicyGroupStoreTrait;
use policy_store::PolicyStore;
use sea_orm_migration::MigrationTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentModuleTrait, BackgroundWorker, RootContext};

use crate::config::AgreementSettings;
use crate::data::sea_orm::migrations::AgreementMigrations;
use crate::entities::agreement::AgreementValidity;
use crate::facades::{AgreementLocalFacade, AgreementPublicResolver};
use crate::http::agreement::AgreementsRouter;
use crate::services::agreement::AgreementServiceTrait;
use crate::services::agreement::service::AgreementService;
use crate::setup::context::AppContext;
use crate::setup::ports::AgreementPorts;
use crate::workers::ExpiryMonitor;

/// Agreements as a module of the negotiation agent, which mounts their routes under its API.
pub struct AgreementModule {
    ctx: Arc<AppContext>,
    service: Arc<dyn AgreementServiceTrait>,
}

impl AgreementModule {
    pub async fn compose(
        settings: &AgreementSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &AgreementPorts,
    ) -> Outcome<Self> {
        let secrets = root.cache_secrets().await;
        let notices = AgreementNotices::open(settings.cache(), secrets.as_ref())?;
        let policies = PolicyStore::compose(settings.cache(), root).await?;
        let validity = AgreementValidity::from_limits(settings.limits())?;
        let ctx = AppContext::build(root, events, ports.clone(), notices, policies, validity);
        let service = Arc::new(AgreementService::new(ctx.clone()));
        Ok(Self { ctx, service })
    }

    /// The context, for negotiation to scope it to its own transactions.
    pub fn context(&self) -> Arc<AppContext> {
        self.ctx.clone()
    }

    /// The compiled policies of the agreements, for the agents of the process.
    pub fn policy_groups(&self) -> Arc<dyn PolicyGroupStoreTrait> {
        self.ctx.group_store.clone()
    }

    /// The published contract, for the agents of the process.
    pub fn facade(&self) -> Arc<dyn AgreementFacadeTrait> {
        Arc::new(AgreementLocalFacade::new(self.service.clone()))
    }

    /// The agreements' public references, for the process's `PublicRefsModule`.
    pub fn public_resolver(&self) -> Arc<dyn PublicResolverTrait> {
        Arc::new(AgreementPublicResolver::new(self.service.clone()))
    }

    /// The management routes; negotiation mounts them under its own API.
    pub fn router(&self) -> AgreementsRouter {
        AgreementsRouter::new(self.service.clone())
    }

    /// Static, so the hosting process's migrator can list them.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        AgreementMigrations::all()
    }
}

impl AgentModuleTrait for AgreementModule {
    fn name(&self) -> &'static str {
        "agreement-agent"
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        vec![Box::new(PeriodicWorker::new(ExpiryMonitor::new(
            self.service.clone(),
        )))]
    }
}
