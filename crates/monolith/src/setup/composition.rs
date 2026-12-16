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

use auth::setup::{AuthModule, SelfParticipantOnboarder};
use axum::Router;
use bff::BffModule;
use catalog_agent::setup::{CatalogAgentModule, CatalogPorts};
use common::config::live::AgentLive;
use common::config::services::traits::ContractsConfigTrait;
use common::config::ApplicationConfig;
use common::facades::AuthPorts;
use common::public_refs::PublicResolverTrait;
use events::setup::EventsModule;
use keystore::KeystoreModule;
use keystore::{KeystoreListener, LiveConfig, IDENTITY_KEY};
use negotiation_agent::setup::{NegotiationAgentModule, NegotiationPorts};
use ymir_config::traits::{ApiConfigTrait, CommonConfigTrait, ConnectionConfigTrait};
use ymir_module_loader::module_group::ModuleGroup;
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::seeders::BootSeeder;
use ymir_module_loader::service_module::ServiceModuleTrait;
use ymir_module_loader::workers::BackgroundWorker;
// The built-in OAuth crate is disabled (identity from Keycloak or the static user).
// use oauth::setup::OAuthModule;
use common::extensions::{ExtensionContext, ExtensionsModule};
use dataplane_remote::configured::ConfiguredDataPlanes;
use policy_api::setup::FrozenExtensions;
use policy_engine::remote::grpc::GrpcExtensions;
use policy_engine::PolicyEngine;
use sea_orm_migration::MigrationTrait;
use tonic::service::RoutesBuilder;
use transfer_agent::setup::{TransferAgentModule, TransferPoints, TransferPorts};
use ymir_core::errors::{Errors, Outcome};

use crate::http::LandingRouter;

/// Every agent module of the process, plus the auth ports and the own-wallet onboarding.
pub struct MonolithModule {
    modules: ModuleGroup,
    api_base: String,
    auth_ports: AuthPorts,
    public_resolvers: Vec<Arc<dyn PublicResolverTrait>>,
    self_participant: Option<SelfParticipantOnboarder>,
}

impl MonolithModule {
    /// Providers are built before their consumers so every facade resolves in-process;
    /// registration order is kept as before.
    pub async fn compose(config: &ApplicationConfig, root: &RootContext) -> Outcome<Self> {
        let events = EventsModule::try_compose(root)?;
        let sink = events.event_sink();
        let (parameters, secrets) = KeystoreModule::build_stores(root, sink.clone());
        let from_file = AgentLive::from_config(config)?;
        AgentLive::install(
            LiveConfig::saved_or(&*parameters, AgentLive::validate, from_file).await,
        );
        let auth = AuthModule::compose(config.ssi_auth()?, root, sink.clone()).await?;
        let auth_ports = auth.local_ports().with_tck(config.common().is_prod());
        // When the certificate changes (`{api}/keystore/identity`), the wallet takes the new key.
        let wallet = auth.wallet_handle();
        let rebind = KeystoreListener::new(
            "identity-rebind",
            events.event_bus(),
            IDENTITY_KEY,
            move || {
                let wallet = wallet.clone();
                async move { wallet.rebind_identity().await }
            },
        );
        let self_participant = Some(auth.self_participant_onboarder());
        Self::compose_inner(
            config,
            root,
            events,
            (parameters, secrets),
            Some(auth),
            auth_ports,
            Some(rebind),
            self_participant,
            true,
        )
        .await
    }

    /// Composes the full monolith graph with pre-built `AuthPorts` (for in-process integration tests).
    pub async fn compose_with_auth_ports(
        config: &ApplicationConfig,
        root: &RootContext,
        auth_ports: AuthPorts,
        include_transfer: bool,
    ) -> Outcome<Self> {
        let events = EventsModule::try_compose(root)?;
        let sink = events.event_sink();
        let (parameters, secrets) = KeystoreModule::build_stores(root, sink);
        let from_file = AgentLive::from_config(config)?;
        AgentLive::install(
            LiveConfig::saved_or(&*parameters, AgentLive::validate, from_file).await,
        );
        Self::compose_inner(
            config,
            root,
            events,
            (parameters, secrets),
            None,
            auth_ports,
            None,
            None,
            include_transfer,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn compose_inner(
        config: &ApplicationConfig,
        root: &RootContext,
        events: EventsModule,
        stores: (
            Arc<dyn keystore::ParameterStore<serde_json::Value>>,
            Arc<dyn keystore::SecretStore>,
        ),
        auth_module: Option<AuthModule>,
        auth_ports: AuthPorts,
        rebind: Option<KeystoreListener>,
        self_participant: Option<SelfParticipantOnboarder>,
        include_transfer: bool,
    ) -> Outcome<Self> {
        let sink = events.event_sink();
        let (parameters, secrets) = stores;
        let (extensions, points) = Self::extensions(config, root).await?;
        let transfer_guard = Arc::new(connector::LateBoundTransferGuard::new());
        let catalog_ports =
            CatalogPorts::local(auth_ports.clone()).with_transfer_guard(transfer_guard.clone());
        let catalog = CatalogAgentModule::compose(
            config.catalog()?,
            root,
            sink.clone(),
            &catalog_ports,
            &extensions,
        )
        .await?;
        let negotiation_ports =
            NegotiationPorts::local(auth_ports.clone(), catalog.catalog_facade());
        let negotiation = NegotiationAgentModule::compose(
            config.contracts()?,
            root,
            sink.clone(),
            &negotiation_ports,
            &extensions,
        )
        .await?;
        // Agreements first: their URNs are typed, the catalog's may be any.
        let public_resolvers = vec![negotiation.public_resolver(), catalog.public_resolver()];

        let catalog_facade = catalog.catalog_facade();
        let connector_facade = catalog.local_connector_instances();
        let agreement_facade = negotiation.agreement_facade();
        let policy_groups = negotiation.policy_groups();

        let mut modules = ModuleGroup::new("monolith").register(catalog);
        if let Some(auth) = auth_module {
            modules = modules.register(auth);
        }
        modules = modules.register(negotiation);

        if include_transfer {
            let transfer_ports = TransferPorts::local(
                config.transfer()?,
                root,
                sink.clone(),
                &extensions,
                &points,
                auth_ports.clone(),
                agreement_facade,
                policy_groups,
                catalog_facade,
                connector_facade,
                Some((parameters.clone(), secrets.clone())),
            )
            .await?;
            if let Some(dp) = transfer_ports.dataplane_module() {
                transfer_guard.bind(dp.active_transfer_guard());
            }
            modules = modules.register(TransferAgentModule::compose(
                config.transfer()?,
                root,
                sink,
                &transfer_ports,
                &extensions,
            )?);
        }

        let mut keystore_mod =
            KeystoreModule::compose_with_stores(config, root, parameters, secrets).with_identity();
        if let Some(listener) = rebind {
            keystore_mod = keystore_mod.with_listener(listener);
        }

        let api_base = config.common().get_api_version();
        let modules = modules
            .register(ExtensionsModule::new(
                extensions.catalogue.clone(),
                &api_base,
                root.validator.clone(),
            ))
            .register(events)
            .register(BffModule::compose(config.gateway()?, root).without_root())
            .register(keystore_mod);
        Ok(Self {
            modules,
            api_base,
            auth_ports,
            public_resolvers,
            self_participant,
        })
    }

    /// Freezes the extension points once for every agent of the process, with our engine.
    async fn extensions(
        config: &ApplicationConfig,
        root: &RootContext,
    ) -> Outcome<(FrozenExtensions, TransferPoints)> {
        let sections = serde_json::to_value(config)
            .map_err(|e| Errors::crazy(format!("config does not serialize: {e}")))?;
        let extensions = config.monolith().extensions();
        let remote = GrpcExtensions::describe(&extensions.grpc).await?;
        let configured = ConfiguredDataPlanes::declare(&extensions.dataplanes).await?;
        let (frozen, points) = FrozenExtensions::freeze_remote(
            ExtensionContext::new(Arc::new(root.clone()), sections),
            extensions.clone(),
            remote,
            |tables| Arc::new(PolicyEngine::new(tables)),
            |freezer| TransferPoints::freeze(freezer, configured),
        )?;
        let max = &config.contracts()?.agreement_limits().max_duration;
        Ok((frozen.with_max_duration(max)?, points))
    }

    /// Auth ports resolved in-process, reused by the process-wide surfaces.
    pub fn auth_ports(&self) -> AuthPorts {
        self.auth_ports.clone()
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
            // OAuthModule::migrations(),
            TransferAgentModule::migrations(),
            KeystoreModule::migrations(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

impl ServiceModuleTrait for MonolithModule {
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
        if let Some(onboarder) = &self.self_participant {
            seeders.push(Box::new(onboarder.clone()));
        }
        seeders.extend(self.modules.seeders());
        seeders
    }
}
