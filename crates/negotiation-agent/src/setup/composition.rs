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

//! Negotiation agent as a composable module: management API and DSP negotiations over one
//! `AppContext`, hosting the agreement agent.

use std::sync::Arc;

use crate::SERVICE_NAME;
use crate::config::NegotiationSettings;
use crate::protocols::dsp::setup::DspModule;
use crate::setup::admin_module::NegotiationAdminModule;
use crate::setup::context::AppContext;
use crate::setup::ports::NegotiationPorts;
use agreement_agent::setup::AgreementModule;
use axum::Router;
use common_access::facades::agreement::AgreementFacadeTrait;
use common_web::public_refs::PublicResolverTrait;
use events::EventSinkTrait;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_api::setup::FrozenExtensions;
use sea_orm_migration::MigrationTrait;
use tonic::service::RoutesBuilder;
use ymir_cache::entity::CacheConfig;
use ymir_core::errors::Outcome;
use ymir_module_loader::AgentModuleTrait;
use ymir_module_loader::ModuleGroup;
use ymir_module_loader::RootContext;

/// Negotiation agent as a module: management API and DSP negotiation.
pub struct NegotiationAgentModule {
    modules: ModuleGroup,
    agreement_facade: Arc<dyn AgreementFacadeTrait>,
    policy_groups: Arc<dyn PolicyGroupStoreTrait>,
    public_resolver: Arc<dyn PublicResolverTrait>,
}

impl NegotiationAgentModule {
    /// Builds the agent and the agreements it hosts on the shared root context, the given
    /// ports and the frozen extensions.
    pub async fn compose(
        config: &NegotiationSettings,
        cache: &CacheConfig,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &NegotiationPorts,
        extensions: &FrozenExtensions,
    ) -> Outcome<Self> {
        let agreements = AgreementModule::compose(
            cache,
            config.agreements(),
            root,
            events.clone(),
            extensions.compiler.clone(),
        )
        .await?;
        let ctx = AppContext::build(config, root, events, ports.clone(), agreements.context());
        let agreement_facade = agreements.facade();
        let policy_groups = agreements.policy_groups();
        let public_resolver = agreements.public_resolver();
        let modules = ModuleGroup::new(SERVICE_NAME)
            .register(DspModule::new(ctx.clone(), extensions)?)
            .register(NegotiationAdminModule::new(
                ctx.clone(),
                agreements.router(),
            ))
            .register(agreements);
        Ok(Self {
            modules,
            agreement_facade,
            policy_groups,
            public_resolver,
        })
    }

    /// The agreements' published contract, for agents that read it in-process.
    pub fn agreement_facade(&self) -> Arc<dyn AgreementFacadeTrait> {
        self.agreement_facade.clone()
    }

    /// Shared persisted compiled policy group store for in-process consumers.
    pub fn policy_groups(&self) -> Arc<dyn PolicyGroupStoreTrait> {
        self.policy_groups.clone()
    }

    /// The agreements' public references, for the process's `PublicRefsModule`.
    pub fn public_resolver(&self) -> Arc<dyn PublicResolverTrait> {
        self.public_resolver.clone()
    }

    /// Static, so the hosting agent's migrator can list them; the agreements' included.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        let mut migrations = crate::data::sea_orm::migrations::get_negotiation_agent_migrations();
        migrations.extend(AgreementModule::migrations());
        migrations
    }
}

impl AgentModuleTrait for NegotiationAgentModule {
    fn name(&self) -> &'static str {
        SERVICE_NAME
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn http(&self) -> Option<(String, Router)> {
        self.modules.http()
    }

    fn grpc(&self, routes: &mut RoutesBuilder) {
        self.modules.grpc(routes);
    }

    fn grpc_descriptors(&self) -> Vec<&'static [u8]> {
        self.modules.grpc_descriptors()
    }

    fn workers(&self) -> Vec<Box<dyn ymir_module_loader::BackgroundWorker>> {
        self.modules.workers()
    }
}
