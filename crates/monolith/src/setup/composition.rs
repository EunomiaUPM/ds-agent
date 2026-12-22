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
use catalog_agent::setup::{CatalogAgentModule, CatalogPorts};
use common_access::facades::auth::AuthPorts;
use common_dsp::routes::keystore::config;
use common_extensions::{ExtensionContext, ExtensionsModule};
use common_web::public_refs::PublicResolverTrait;
use dataplane_remote::configured::ConfiguredDataPlanes;
use events::config::EventNodeIdentity;
use events::EventsModule;
use negotiation_agent::setup::{NegotiationAgentModule, NegotiationPorts};
use policy_api::setup::FrozenExtensions;
use policy_engine::remote::grpc::GrpcExtensions;
use policy_engine::PolicyEngine;
use sea_orm_migration::MigrationTrait;
use tonic::service::RoutesBuilder;
use transfer_agent::setup::{TransferAgentModule, TransferPoints, TransferPorts};
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::utils::read;
use ymir_keystore::{
    ConfigSections, KeystoreListener, KeystoreModule, KeystoreStores, IDENTITY_KEY,
};
use ymir_module_loader::config::ConnectionConfigTrait;
use ymir_module_loader::{
    AgentModuleTrait, BackgroundWorker, BootSeeder, ModuleGroup, RootContext,
};

use crate::{ConfigRouter, DsAgentConfig, LandingRouter};

/// Every agent module of the process, plus the auth ports and the own-wallet onboarding.
pub struct MonolithModule {
    modules: ModuleGroup,
    api_base: String,
    auth_ports: AuthPorts,
    public_resolvers: Vec<Arc<dyn PublicResolverTrait>>,
    self_participant: Option<AuthSeeder>,
    node_identity: Arc<EventNodeIdentity>,
}

/// What the composition of the agents shares, beyond the config and the root context.
struct Shared {
    events: EventsModule,
    stores: KeystoreStores,
    sections: ConfigSections,
}

impl MonolithModule {
    /// Providers are built before their consumers so every facade resolves in-process;
    /// registration order is kept as before.
    pub async fn compose(config: &DsAgentConfig, root: &RootContext) -> Outcome<Self> {
        let shared = Self::shared(config, root).await?;
        let sink = shared.events.event_sink();
        let openapi = read(config.openapi_path())?;
        let auth =
            AuthModule::compose(config.address(), config.auth(), openapi, root, sink).await?;
        let auth_ports = auth.local_ports().with_tck(config.connection().is_prod);
        // When the certificate changes (`{api}/keystore/identity`), the wallet takes the new key.
        let wallet = auth.wallet_handle();
        let rebind = KeystoreListener::new(
            "identity-rebind",
            shared.events.event_bus(),
            IDENTITY_KEY,
            move || {
                let wallet = wallet.clone();
                async move { wallet.rebind_identity().await }
            },
        );
        let self_participant = Some(auth.seeder(shared.events.node_identity()));
        Self::compose_inner(
            config,
            root,
            shared,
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
        config: &DsAgentConfig,
        root: &RootContext,
        auth_ports: AuthPorts,
        include_transfer: bool,
    ) -> Outcome<Self> {
        let shared = Self::shared(config, root).await?;
        Self::compose_inner(
            config,
            root,
            shared,
            None,
            auth_ports,
            None,
            None,
            include_transfer,
        )
        .await
    }

    /// The event bus, the keystore stores and the editable sections, with what was saved loaded.
    async fn shared(config: &DsAgentConfig, root: &RootContext) -> Outcome<Shared> {
        let events = EventsModule::compose(root, config)?;
        let stores = KeystoreStores::build(root, events.event_sink());
        let sections = Self::sections(config, &stores);
        sections.load_saved(root.overwrite_config).await?;
        Ok(Shared {
            events,
            stores,
            sections,
        })
    }

    /// What can change at runtime, under `{api}/keystore/live`; the legal person only with Gaia-X.
    fn sections(config: &DsAgentConfig, stores: &KeystoreStores) -> ConfigSections {
        let auth = config.auth();
        let sections = ConfigSections::new(stores.parameters.clone())
            .with("display", auth.display().clone())
            .with("requested_vcs", auth.requested_vcs().clone())
            .with("proxy", config.proxy().clone());
        match auth.legal_person() {
            Some(legal_person) => sections.with("legal_person", legal_person.clone()),
            None => sections,
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn compose_inner(
        config: &DsAgentConfig,
        root: &RootContext,
        shared: Shared,
        auth_module: Option<AuthModule>,
        auth_ports: AuthPorts,
        rebind: Option<KeystoreListener>,
        self_participant: Option<AuthSeeder>,
        include_transfer: bool,
    ) -> Outcome<Self> {
        let Shared {
            events,
            stores,
            sections,
        } = shared;
        let sink = events.event_sink();
        let node_identity = events.node_identity();
        let (extensions, points) = Self::extensions(config, root).await?;
        let transfer_guard = Arc::new(connector::LateBoundTransferGuard::new());
        let catalog_ports =
            CatalogPorts::local(auth_ports.clone()).with_transfer_guard(transfer_guard.clone());
        let catalog = CatalogAgentModule::compose(
            &config.catalog(),
            config.cache(),
            root,
            sink.clone(),
            &catalog_ports,
            &extensions,
        )
        .await?;
        let negotiation_ports =
            NegotiationPorts::local(auth_ports.clone(), catalog.catalog_facade());
        let negotiation = NegotiationAgentModule::compose(
            &config.negotiation(),
            config.cache(),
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
            let transfer = config.transfer();
            let transfer_ports = TransferPorts::local(
                &transfer,
                root,
                sink.clone(),
                &extensions,
                &points,
                auth_ports.clone(),
                agreement_facade,
                policy_groups,
                catalog_facade,
                connector_facade,
                Some(stores.clone()),
            )
            .await?;
            if let Some(dp) = transfer_ports.dataplane_module() {
                transfer_guard.bind(dp.active_transfer_guard());
            }
            modules = modules.register(TransferAgentModule::compose(
                &transfer,
                root,
                sink,
                &transfer_ports,
                &extensions,
            )?);
        }

        let keystore = Self::keystore(config, root, stores, sections)?;
        let keystore = match rebind {
            Some(listener) => keystore.with_listener(listener),
            None => keystore,
        };

        let api_base = config.api_path();
        let modules = modules
            .register(ExtensionsModule::new(
                extensions.catalogue.clone(),
                &api_base,
                root.validator.clone(),
            ))
            .register(events)
            .register(BffModule::compose(config.gateway(), root).without_root())
            .register(keystore);
        Ok(Self {
            modules,
            api_base,
            auth_ports,
            public_resolvers,
            self_participant,
            node_identity,
        })
    }

    /// Parameters and secrets, the agent's certificate, the editable sections and the config it
    /// booted with (`/config`).
    fn keystore(
        config: &DsAgentConfig,
        root: &RootContext,
        stores: KeystoreStores,
        sections: ConfigSections,
    ) -> Outcome<KeystoreModule> {
        let booted = serde_json::to_value(config)
            .map_err(|e| Errors::crazy("config does not serialize").with_source(e))?;
        Ok(KeystoreModule::compose_with_stores(config, root, stores)
            .with_identity()
            .with_sections(sections)
            .with_routes(config::PREFIX, ConfigRouter::new(booted).router()))
    }

    /// Freezes the extension points once for every agent of the process, with our engine.
    async fn extensions(
        config: &DsAgentConfig,
        root: &RootContext,
    ) -> Outcome<(FrozenExtensions, TransferPoints)> {
        let sections = serde_json::to_value(config)
            .map_err(|e| Errors::crazy(format!("config does not serialize: {e}")))?;
        let extensions = config.extensions();
        let remote = GrpcExtensions::describe(&extensions.grpc).await?;
        let configured = ConfiguredDataPlanes::declare(&extensions.dataplanes).await?;
        let (frozen, points) = FrozenExtensions::freeze_remote(
            ExtensionContext::new(Arc::new(root.clone()), sections),
            extensions.clone(),
            remote,
            |tables| Arc::new(PolicyEngine::new(tables)),
            |freezer| TransferPoints::freeze(freezer, configured),
        )?;
        let max = &config.agreements().max_duration;
        Ok((frozen.with_max_duration(max)?, points))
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
        if let Some(onboarder) = &self.self_participant {
            seeders.push(Box::new(onboarder.clone()));
        }
        seeders.extend(self.modules.seeders());
        seeders
    }
}
