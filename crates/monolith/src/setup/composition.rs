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

//! Every agent as one module group, sharing the root context and a single event bus.

use std::sync::Arc;

use auth::setup::{AuthModule, AuthSeeder};
use axum::Router;
use bff::BffModule;
use catalog_agent::setup::CatalogAgentModule;
use common_access::facades::auth::AuthPorts;
use common_extensions::ExtensionsModule;
use common_web::public_refs::PublicResolverTrait;
use connector::LateBoundTransferGuard;
use events::config::EventNodeIdentity;
use events::EventsModule;
use negotiation_agent::setup::NegotiationAgentModule;
use sea_orm_migration::MigrationTrait;
use tonic::service::RoutesBuilder;
use transfer_agent::setup::TransferAgentModule;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::Outcome;
use ymir_keystore::KeystoreModule;
use ymir_module_loader::config::ConnectionConfigTrait;
use ymir_module_loader::{
    AgentModuleTrait, BackgroundWorker, BootSeeder, ModuleGroup, RootContext,
};

use super::agents::Agents;
use super::extensions::Extensions;
use super::own_auth::OwnAuth;
use super::shared::Shared;
use crate::{DsAgentConfig, LandingRouter};

/// Every agent module of the process, plus the auth ports and the own-wallet onboarding.
pub struct MonolithModule {
    modules: ModuleGroup,
    api_base: String,
    auth_ports: AuthPorts,
    public_resolvers: Vec<Arc<dyn PublicResolverTrait>>,
    onboarder: Option<AuthSeeder>,
    node_identity: Arc<EventNodeIdentity>,
}

impl MonolithModule {
    pub async fn compose(config: &DsAgentConfig, root: &RootContext) -> Outcome<Self> {
        let shared = Shared::compose(config, root).await?;
        let auth = OwnAuth::compose(config, root, &shared.events).await?;
        let ports = auth
            .module
            .local_ports()
            .with_tck(config.connection().is_prod);
        Self::compose_over(config, root, shared, ports, Some(auth), true).await
    }

    /// The same over pre-built `auth_ports`, without the auth agent (for in-process integration
    /// tests).
    pub async fn compose_with_auth_ports(
        config: &DsAgentConfig,
        root: &RootContext,
        auth_ports: AuthPorts,
        include_transfer: bool,
    ) -> Outcome<Self> {
        let shared = Shared::compose(config, root).await?;
        Self::compose_over(config, root, shared, auth_ports, None, include_transfer).await
    }

    /// Every other agent, each after the ones whose facades it uses, and the modules of the process.
    async fn compose_over(
        config: &DsAgentConfig,
        root: &RootContext,
        shared: Shared,
        auth_ports: AuthPorts,
        own_auth: Option<OwnAuth>,
        include_transfer: bool,
    ) -> Outcome<Self> {
        // ===== AGENTS ============================================================================
        let extensions = Extensions::freeze(config, root).await?;
        let agents = Agents {
            config,
            root,
            shared: &shared,
            auth: &auth_ports,
            extensions: &extensions,
        };
        let guard = Arc::new(LateBoundTransferGuard::new());
        let catalog = agents.catalog(&guard).await?;
        let negotiation = agents.negotiation(&catalog).await?;
        let transfer = match include_transfer {
            true => Some(agents.transfer(&catalog, &negotiation, &guard).await?),
            false => None,
        };
        // Agreements first: their URNs are typed, the catalog's may be any.
        let public_resolvers = vec![negotiation.public_resolver(), catalog.public_resolver()];

        // ===== MODULES OF THE PROCESS ============================================================
        let api_base = config.api_path();
        let node_identity = shared.events.node_identity();
        let (events, mut keystore) = shared.into_modules(config, root)?;
        let catalogue = ExtensionsModule::new(
            extensions.frozen.catalogue.clone(),
            &api_base,
            root.validator.clone(),
        );
        let gateway = BffModule::compose(config.gateway(), root).without_root();

        // ===== ALL TOGETHER ======================================================================
        let mut onboarder = None;
        let mut modules = ModuleGroup::new("monolith").register(catalog);
        if let Some(auth) = own_auth {
            modules = modules.register(auth.module);
            keystore = keystore.with_listener(auth.rebind);
            onboarder = Some(auth.onboarder);
        }
        modules = modules.register(negotiation);
        if let Some(transfer) = transfer {
            modules = modules.register(transfer);
        }
        let modules = modules
            .register(catalogue)
            .register(events)
            .register(gateway)
            .register(keystore);
        Ok(Self {
            modules,
            api_base,
            auth_ports,
            public_resolvers,
            onboarder,
            node_identity,
        })
    }

    /// Auth ports resolved in-process, reused by the process-wide surfaces.
    pub fn auth_ports(&self) -> AuthPorts {
        self.auth_ports.clone()
    }

    /// Who this node is in the events it emits; tests without auth set the participant themselves.
    pub fn node_identity(&self) -> Arc<EventNodeIdentity> {
        self.node_identity.clone()
    }

    /// The public references of every agent in the process.
    pub fn public_resolvers(&self) -> Vec<Arc<dyn PublicResolverTrait>> {
        self.public_resolvers.clone()
    }

    /// Static aggregation in cross-crate FK order; `MigratorTrait` cannot drive `compose`.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        [
            CatalogAgentModule::migrations(),
            NegotiationAgentModule::migrations(),
            EventsModule::migrations(),
            AuthModule::migrations(),
            TransferAgentModule::migrations(),
            KeystoreModule::migrations(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

impl AgentModuleTrait for MonolithModule {
    fn name(&self) -> &'static str {
        "monolith"
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn http(&self) -> Option<(String, Router)> {
        let landing = LandingRouter::for_api_base(&self.api_base).router();
        let router = match self.modules.http() {
            Some((prefix, router)) if prefix.is_empty() => router.merge(landing),
            Some((prefix, router)) => Router::new().nest(&prefix, router).merge(landing),
            None => landing,
        };
        Some((String::new(), router))
    }

    fn grpc(&self, routes: &mut RoutesBuilder) {
        self.modules.grpc(routes);
    }

    fn grpc_descriptors(&self) -> Vec<&'static [u8]> {
        self.modules.grpc_descriptors()
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        self.modules.workers()
    }

    /// The own-wallet onboarding (monolith only) first, then every module's seeders.
    fn seeders(&self) -> Vec<Box<dyn BootSeeder>> {
        let mut seeders: Vec<Box<dyn BootSeeder>> = Vec::new();
        if let Some(onboarder) = &self.onboarder {
            seeders.push(Box::new(onboarder.clone()));
        }
        seeders.extend(self.modules.seeders());
        seeders
    }
}
