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

//! What every catalog module uses: config, repos, events, cache, ports, the profile registry and
//! the services built on them.

use std::sync::{Arc, OnceLock, Weak};

use common::config::services::CatalogConfig;
use common::db::{
    JoinedUnitOfWorkFactory, ScopedContextTrait, SeaOrmUnitOfWorkFactory, UnitOfWork,
    UnitOfWorkFactoryTrait,
};
use common::flow::CheckpointExtensions;
use events::EventSinkTrait;
use policy_api::compiled::{CompiledCache, CompiledGovernance, PolicyCompiler};
use policy_api::services::credentials::CredentialSource;
use policy_api::services::decision::PolicyDecisionPointTrait;
use policy_api::setup::FrozenExtensions;
use ymir_module_loader::root_context::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::cache::CatalogCacheTrait;
use crate::data::factory::DataFactory;
use crate::data::sea_orm::factory::SeaOrmDataFactory;
use crate::profiles::ProfileRegistry;
use crate::services::catalog_import::service::CatalogImportService;
use crate::services::catalog_import::CatalogImportServiceTrait;
use crate::services::clauses::service::ClauseService;
use crate::services::clauses::ClauseServiceTrait;
use crate::services::closure::service::ClosureService;
use crate::services::closure::ClosureServiceTrait;
use crate::services::dataset_offerings::service::DatasetOfferingService;
use crate::services::dataset_offerings::DatasetOfferingServiceTrait;
use crate::services::doctor::service::DoctorService;
use crate::services::doctor::DoctorServiceTrait;
use crate::services::effective_offers::service::EffectiveOffersService;
use crate::services::effective_offers::EffectiveOffersServiceTrait;
use crate::services::federated_catalog::service::FederatedCatalogService;
use crate::services::federated_catalog::FederatedCatalogServiceTrait;
use crate::services::governance::service::GovernanceService;
use crate::services::governance::GovernanceServiceTrait;
use crate::services::main_catalog::service::MainCatalogService;
use crate::services::main_catalog::MainCatalogServiceTrait;
use crate::services::odrl_policies::service::OdrlPolicyService;
use crate::services::odrl_policies::OdrlPolicyServiceTrait;
use crate::services::peer_catalogs::service::PeerCatalogService;
use crate::services::peer_catalogs::PeerCatalogServiceTrait;
use crate::services::policy_composition::service::PolicyCompositionService;
use crate::services::policy_composition::PolicyCompositionServiceTrait;
use crate::services::policy_templates::service::PolicyTemplateService;
use crate::services::policy_templates::PolicyTemplateServiceTrait;
use crate::services::projection::service::ProjectionService;
use crate::services::projection::ProjectionServiceTrait;
use crate::services::registry::service::RegistryService;
use crate::services::registry::RegistryServiceTrait;
use crate::services::resource_policies::service::ResourcePoliciesService;
use crate::services::resource_policies::ResourcePoliciesServiceTrait;
use crate::services::resources::service::ResourceService;
use crate::services::resources::ResourceServiceTrait;
use crate::services::schemas::service::SchemaService;
use crate::services::schemas::SchemaServiceTrait;
use crate::setup::ports::CatalogPorts;

/// Strong on the long-lived root context, weak on transaction-scoped clones so `Arc<TxCell>` drops cleanly.
#[derive(Clone)]
pub(crate) enum CtxRef {
    Root(Arc<AppContext>),
    Scoped(Weak<AppContext>),
}

impl CtxRef {
    pub(crate) fn upgrade(&self) -> Arc<AppContext> {
        match self {
            Self::Root(ctx) => ctx.clone(),
            Self::Scoped(weak) => weak
                .upgrade()
                .expect("scoped AppContext is alive while its services execute"),
        }
    }
}

/// The policy pieces frozen at boot: the catalog compiles offers and governance with them and
/// decides who discovers what.
#[derive(Clone)]
pub struct CatalogPolicy {
    pub pdp: Arc<dyn PolicyDecisionPointTrait>,
    pub compiler: Arc<PolicyCompiler>,
    pub compiled: Arc<CompiledCache>,
    /// Governance compiled, kept apart from contracts.
    pub governance: Arc<CompiledCache<CompiledGovernance>>,
    pub checkpoints: Arc<CheckpointExtensions>,
    /// What a peer holds, for the governance that asks credentials.
    pub credentials: CredentialSource,
}

impl CatalogPolicy {
    pub fn of(extensions: &FrozenExtensions) -> Self {
        Self {
            pdp: extensions.pdp.clone(),
            compiler: extensions.compiler.clone(),
            compiled: extensions.compiled.clone(),
            governance: Arc::new(CompiledCache::new(1024)),
            checkpoints: extensions.checkpoints.clone(),
            credentials: extensions.credentials.clone(),
        }
    }
}

/// The catalog agent's context; every service, router and adapter keeps it whole.
pub struct AppContext {
    pub config: Arc<CatalogConfig>,
    pub repos: Arc<dyn DataFactory>,
    pub events: Arc<dyn EventSinkTrait>,
    pub cache: Arc<dyn CatalogCacheTrait>,
    pub ports: CatalogPorts,
    pub policy: CatalogPolicy,
    pub oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
    pub units: Arc<dyn UnitOfWorkFactoryTrait>,
    /// The profile adapters the composition registered.
    pub profiles: ProfileRegistry,
    pub(crate) defer_side_effects: bool,
    services: OnceLock<CatalogServices>,
}

/// The agent's own services; they keep the context, so they are attached once it exists.
#[derive(Clone)]
pub struct CatalogServices {
    pub resources: Arc<dyn ResourceServiceTrait>,
    pub closures: Arc<dyn ClosureServiceTrait>,
    pub offers: Arc<dyn OdrlPolicyServiceTrait>,
    pub templates: Arc<dyn PolicyTemplateServiceTrait>,
    pub composition: Arc<dyn PolicyCompositionServiceTrait>,
    pub offerings: Arc<dyn DatasetOfferingServiceTrait>,
    pub peer_catalogs: Arc<dyn PeerCatalogServiceTrait>,
    pub federated_catalog: Arc<dyn FederatedCatalogServiceTrait>,
    pub main_catalog: Arc<dyn MainCatalogServiceTrait>,
    pub doctor: Arc<dyn DoctorServiceTrait>,
    pub governance: Arc<dyn GovernanceServiceTrait>,
    pub effective_offers: Arc<dyn EffectiveOffersServiceTrait>,
    pub clauses: Arc<dyn ClauseServiceTrait>,
    pub resource_policies: Arc<dyn ResourcePoliciesServiceTrait>,
    pub projections: Arc<dyn ProjectionServiceTrait>,
    pub imports: Arc<dyn CatalogImportServiceTrait>,
    pub schemas: Arc<dyn SchemaServiceTrait>,
    pub registry: Arc<dyn RegistryServiceTrait>,
    own_resources: bool,
    own_offers: bool,
    own_schemas: bool,
    own_offerings: bool,
}

impl CatalogServices {
    /// The real services over the context's repos, cache and events.
    pub fn own(ctx: &Arc<AppContext>) -> Self {
        Self {
            resources: Arc::new(ResourceService::new(ctx.clone())),
            closures: Arc::new(ClosureService::new(ctx.clone())),
            offers: Arc::new(OdrlPolicyService::new(ctx.clone())),
            templates: Arc::new(PolicyTemplateService::new(ctx.clone())),
            composition: Arc::new(PolicyCompositionService::new(ctx.clone())),
            offerings: Arc::new(DatasetOfferingService::new(ctx.clone())),
            peer_catalogs: Arc::new(PeerCatalogService::new(ctx.clone())),
            federated_catalog: Arc::new(FederatedCatalogService::new(
                ctx.config.federated_catalog().cloned(),
            )),
            main_catalog: Arc::new(MainCatalogService::new(ctx.clone())),
            doctor: Arc::new(DoctorService::new(ctx.clone())),
            governance: Arc::new(GovernanceService::new(ctx.clone())),
            effective_offers: Arc::new(EffectiveOffersService::new(ctx.clone())),
            clauses: Arc::new(ClauseService::new(ctx.clone())),
            resource_policies: Arc::new(ResourcePoliciesService::new(ctx.clone())),
            projections: Arc::new(ProjectionService::new(ctx.clone())),
            imports: Arc::new(CatalogImportService::new(ctx.clone())),
            schemas: Arc::new(SchemaService::new(ctx.clone())),
            registry: Arc::new(RegistryService::new(ctx.clone())),
            own_resources: true,
            own_offers: true,
            own_schemas: true,
            own_offerings: true,
        }
    }

    pub fn override_resources(&mut self, service: Arc<dyn ResourceServiceTrait>) {
        self.resources = service;
        self.own_resources = false;
    }

    pub fn override_offers(&mut self, service: Arc<dyn OdrlPolicyServiceTrait>) {
        self.offers = service;
        self.own_offers = false;
    }

    pub fn override_schemas(&mut self, service: Arc<dyn SchemaServiceTrait>) {
        self.schemas = service;
        self.own_schemas = false;
    }

    fn scoped(&self, ctx: &Arc<AppContext>) -> Self {
        Self {
            resources: if self.own_resources {
                Arc::new(ResourceService::new_scoped(ctx))
            } else {
                self.resources.clone()
            },
            offers: if self.own_offers {
                Arc::new(OdrlPolicyService::new_scoped(ctx))
            } else {
                self.offers.clone()
            },
            schemas: if self.own_schemas {
                Arc::new(SchemaService::new_scoped(ctx))
            } else {
                self.schemas.clone()
            },
            offerings: if self.own_offerings {
                Arc::new(DatasetOfferingService::new_scoped(ctx))
            } else {
                self.offerings.clone()
            },
            closures: self.closures.clone(),
            templates: self.templates.clone(),
            composition: self.composition.clone(),
            peer_catalogs: self.peer_catalogs.clone(),
            federated_catalog: self.federated_catalog.clone(),
            main_catalog: self.main_catalog.clone(),
            doctor: self.doctor.clone(),
            governance: self.governance.clone(),
            effective_offers: Arc::new(EffectiveOffersService::new_scoped(ctx)),
            clauses: self.clauses.clone(),
            resource_policies: self.resource_policies.clone(),
            projections: self.projections.clone(),
            imports: self.imports.clone(),
            registry: self.registry.clone(),
            own_resources: self.own_resources,
            own_offers: self.own_offers,
            own_schemas: self.own_schemas,
            own_offerings: self.own_offerings,
        }
    }
}

impl AppContext {
    /// SeaORM repos on the shared pool, transactional UoW, cache, events, ports, and own services.
    pub fn build(
        config: &CatalogConfig,
        root: &RootContext,
        cache: Arc<dyn CatalogCacheTrait>,
        events: Arc<dyn EventSinkTrait>,
        ports: CatalogPorts,
        policy: CatalogPolicy,
    ) -> Arc<Self> {
        let ctx = Self::with_units(
            Arc::new(config.clone()),
            Arc::new(SeaOrmDataFactory::new(root.db.clone())),
            cache,
            events,
            ports,
            policy,
            root.validator.clone(),
            Arc::new(SeaOrmUnitOfWorkFactory::new(root.db.clone())),
        );
        ctx.attach(CatalogServices::own(&ctx));
        ctx
    }

    /// Builds a context with an explicit unit-of-work factory; `attach` completes it.
    #[allow(clippy::too_many_arguments)]
    pub fn with_units(
        config: Arc<CatalogConfig>,
        repos: Arc<dyn DataFactory>,
        cache: Arc<dyn CatalogCacheTrait>,
        events: Arc<dyn EventSinkTrait>,
        ports: CatalogPorts,
        policy: CatalogPolicy,
        oauth_validator: Arc<dyn OauthTokenValidatorTrait>,
        units: Arc<dyn UnitOfWorkFactoryTrait>,
    ) -> Arc<Self> {
        Arc::new(Self {
            config,
            repos,
            events,
            cache,
            ports,
            policy,
            oauth_validator,
            units,
            profiles: ProfileRegistry::default(),
            defer_side_effects: false,
            services: OnceLock::new(),
        })
    }

    /// Attaches the services; only the first call counts.
    pub fn attach(&self, services: CatalogServices) {
        let _ = self.services.set(services);
    }

    pub fn resources(&self) -> &Arc<dyn ResourceServiceTrait> {
        &self.services().resources
    }

    pub fn closures(&self) -> &Arc<dyn ClosureServiceTrait> {
        &self.services().closures
    }

    pub fn registry(&self) -> &Arc<dyn RegistryServiceTrait> {
        &self.services().registry
    }

    pub fn offers(&self) -> &Arc<dyn OdrlPolicyServiceTrait> {
        &self.services().offers
    }

    pub fn templates(&self) -> &Arc<dyn PolicyTemplateServiceTrait> {
        &self.services().templates
    }

    pub fn composition(&self) -> &Arc<dyn PolicyCompositionServiceTrait> {
        &self.services().composition
    }

    pub fn offerings(&self) -> &Arc<dyn DatasetOfferingServiceTrait> {
        &self.services().offerings
    }

    pub fn peer_catalogs(&self) -> &Arc<dyn PeerCatalogServiceTrait> {
        &self.services().peer_catalogs
    }

    pub fn federated_catalog(&self) -> &Arc<dyn FederatedCatalogServiceTrait> {
        &self.services().federated_catalog
    }

    pub fn main_catalog(&self) -> &Arc<dyn MainCatalogServiceTrait> {
        &self.services().main_catalog
    }

    pub fn doctor(&self) -> &Arc<dyn DoctorServiceTrait> {
        &self.services().doctor
    }

    pub fn governance(&self) -> &Arc<dyn GovernanceServiceTrait> {
        &self.services().governance
    }

    pub fn effective_offers(&self) -> &Arc<dyn EffectiveOffersServiceTrait> {
        &self.services().effective_offers
    }

    pub fn clauses(&self) -> &Arc<dyn ClauseServiceTrait> {
        &self.services().clauses
    }

    pub fn resource_policies(&self) -> &Arc<dyn ResourcePoliciesServiceTrait> {
        &self.services().resource_policies
    }

    pub fn projections(&self) -> &Arc<dyn ProjectionServiceTrait> {
        &self.services().projections
    }

    pub fn imports(&self) -> &Arc<dyn CatalogImportServiceTrait> {
        &self.services().imports
    }

    pub fn schemas(&self) -> &Arc<dyn SchemaServiceTrait> {
        &self.services().schemas
    }

    fn services(&self) -> &CatalogServices {
        self.services
            .get()
            .expect("services are attached before any module runs")
    }
}

impl ScopedContextTrait for AppContext {
    fn scoped(self: &Arc<Self>, uow: &UnitOfWork) -> Arc<Self> {
        let repos = match uow.executor() {
            Some(exec) => self.repos.scoped(exec),
            None => self.repos.clone(),
        };
        let events = self
            .events
            .within(uow)
            .unwrap_or_else(|| self.events.clone());
        let scoped = Arc::new(Self {
            config: self.config.clone(),
            repos,
            events,
            cache: self.cache.clone(),
            ports: self.ports.clone(),
            policy: self.policy.clone(),
            oauth_validator: self.oauth_validator.clone(),
            units: Arc::new(JoinedUnitOfWorkFactory::new(uow)),
            profiles: self.profiles.clone(),
            defer_side_effects: true,
            services: OnceLock::new(),
        });
        if let Some(existing) = self.services.get() {
            scoped.attach(existing.scoped(&scoped));
        }
        scoped
    }

    fn units(&self) -> &Arc<dyn UnitOfWorkFactoryTrait> {
        &self.units
    }
}
