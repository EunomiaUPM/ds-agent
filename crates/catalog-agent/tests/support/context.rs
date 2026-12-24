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

//! An `AppContext` over mocks; every double left out is a bare mock, so touching it fails.

use std::sync::Arc;

use catalog_agent::cache::{CatalogCacheTrait, NoopCatalogCache};
use catalog_agent::config::{AgentSettings, CatalogConfig};
use catalog_agent::data::factory::DataFactory;
use catalog_agent::data::repo::auth_outbox::{AuthOutboxRepoTrait, MockAuthOutboxRepoTrait};
use catalog_agent::data::repo::clauses::{ClauseRepoTrait, MockClauseRepoTrait};
use catalog_agent::data::repo::governance::{GovernanceRepoTrait, MockGovernanceRepoTrait};
use catalog_agent::data::repo::odrl_offer::{MockOdrlOfferRepoTrait, OdrlOfferRepoTrait};
use catalog_agent::data::repo::policy_template::{
    MockPolicyTemplateRepoTrait, PolicyTemplateRepoTrait,
};
use catalog_agent::data::repo::resource::{MockResourceRepoTrait, ResourceRepoTrait};
use catalog_agent::data::repo::schema::{MockSchemaRepoTrait, SchemaRepoTrait};
use catalog_agent::entities::auth_projection::AuthProjection;
use catalog_agent::profiles::dcat3::Dcat3;
use catalog_agent::profiles::dcat_ap::DcatAp;
use catalog_agent::profiles::dsp::DspProfileAdapter;
use catalog_agent::profiles::shared::dcat::DcatAdapter;
use catalog_agent::services::catalog_import::CatalogImportServiceTrait;
use catalog_agent::services::closure::ClosureServiceTrait;
use catalog_agent::services::doctor::DoctorServiceTrait;
use catalog_agent::services::odrl_policies::OdrlPolicyServiceTrait;
use catalog_agent::services::policy_composition::PolicyCompositionServiceTrait;
use catalog_agent::services::policy_templates::PolicyTemplateServiceTrait;
use catalog_agent::services::projection::ProjectionServiceTrait;
use catalog_agent::services::registry::MockRegistryServiceTrait;
use catalog_agent::services::resources::ResourceServiceTrait;
use catalog_agent::services::schemas::SchemaServiceTrait;
use catalog_agent::setup::context::{AppContext, CatalogPolicy, CatalogServices};
use catalog_agent::setup::AgentPorts;
use common_access::facades::auth::grants::{GrantsFacadeTrait, MockGrantsFacadeTrait};
use common_access::facades::auth::participants::{
    MockParticipantsFacadeTrait, ParticipantsFacadeTrait,
};
use common_access::facades::auth::registry::{MockRegistryFacadeTrait, RegistryFacadeTrait};
use common_access::facades::auth::AuthPorts;
use common_test_utils::grpc::StubTokenValidator;
use events::NoopEventSink;
use policy_api::services::credentials::PeerCredentialsTrait;
use ymir_cache::entity::CacheConfig;
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_data::repo::sea_orm::{AutocommitUnitOfWorkFactory, Executor, UnitOfWorkFactoryTrait};

use crate::support::extensions::TestExtensions;

/// The repos a test hands in.
#[derive(Clone)]
struct StubRepos {
    resources: Arc<dyn ResourceRepoTrait>,
    offers: Arc<dyn OdrlOfferRepoTrait>,
    templates: Arc<dyn PolicyTemplateRepoTrait>,
    schemas: Arc<dyn SchemaRepoTrait>,
    governance: Arc<dyn GovernanceRepoTrait>,
    clauses: Arc<dyn ClauseRepoTrait>,
    outbox: Arc<dyn AuthOutboxRepoTrait>,
}

impl DataFactory for StubRepos {
    fn resource_repo(&self) -> Arc<dyn ResourceRepoTrait> {
        self.resources.clone()
    }

    fn odrl_offer_repo(&self) -> Arc<dyn OdrlOfferRepoTrait> {
        self.offers.clone()
    }

    fn policy_template_repo(&self) -> Arc<dyn PolicyTemplateRepoTrait> {
        self.templates.clone()
    }

    fn schema_repo(&self) -> Arc<dyn SchemaRepoTrait> {
        self.schemas.clone()
    }

    fn governance_repo(&self) -> Arc<dyn GovernanceRepoTrait> {
        self.governance.clone()
    }

    fn clause_repo(&self) -> Arc<dyn ClauseRepoTrait> {
        self.clauses.clone()
    }

    fn auth_outbox_repo(&self) -> Arc<dyn AuthOutboxRepoTrait> {
        self.outbox.clone()
    }

    fn scoped(&self, _exec: &Executor) -> Arc<dyn DataFactory> {
        Arc::new(self.clone())
    }
}

/// Builds an `AppContext` with the three profiles registered; services left out are the real
/// ones over the given repos.
pub struct TestContext {
    repos: StubRepos,
    cache: Arc<dyn CatalogCacheTrait>,
    units: Arc<dyn UnitOfWorkFactoryTrait>,
    grants: Arc<dyn GrantsFacadeTrait>,
    mates: Arc<dyn ParticipantsFacadeTrait>,
    auth_registry: Option<Arc<dyn RegistryFacadeTrait>>,
    resources: Option<Arc<dyn ResourceServiceTrait>>,
    closures: Option<Arc<dyn ClosureServiceTrait>>,
    offers: Option<Arc<dyn OdrlPolicyServiceTrait>>,
    templates: Option<Arc<dyn PolicyTemplateServiceTrait>>,
    composition: Option<Arc<dyn PolicyCompositionServiceTrait>>,
    doctor: Option<Arc<dyn DoctorServiceTrait>>,
    projections: Option<Arc<dyn ProjectionServiceTrait>>,
    imports: Option<Arc<dyn CatalogImportServiceTrait>>,
    schemas: Option<Arc<dyn SchemaServiceTrait>>,
    credentials: Option<Arc<dyn PeerCredentialsTrait>>,
    section: CatalogConfig,
}

impl TestContext {
    pub fn new() -> Self {
        Self {
            repos: StubRepos {
                resources: Arc::new(MockResourceRepoTrait::new()),
                offers: Arc::new(MockOdrlOfferRepoTrait::new()),
                templates: Arc::new(MockPolicyTemplateRepoTrait::new()),
                schemas: Arc::new(MockSchemaRepoTrait::new()),
                governance: Arc::new(Self::ungoverned()),
                clauses: Arc::new(Self::without_clauses()),
                outbox: Arc::new(Self::unprojected()),
            },
            cache: Arc::new(NoopCatalogCache),
            units: Arc::new(AutocommitUnitOfWorkFactory),
            grants: Arc::new(MockGrantsFacadeTrait::new()),
            mates: Arc::new(MockParticipantsFacadeTrait::new()),
            auth_registry: None,
            resources: None,
            closures: None,
            offers: None,
            templates: None,
            composition: None,
            doctor: None,
            projections: None,
            imports: None,
            schemas: None,
            credentials: None,
            section: CatalogConfig::default(),
        }
    }

    /// Where governance asks what a peer holds; without it, credentials are refused.
    pub fn credentials(mut self, source: impl PeerCredentialsTrait + 'static) -> Self {
        self.credentials = Some(Arc::new(source));
        self
    }

    pub fn resource_repo(mut self, repo: impl ResourceRepoTrait + 'static) -> Self {
        self.repos.resources = Arc::new(repo);
        self
    }

    pub fn offer_repo(mut self, repo: impl OdrlOfferRepoTrait + 'static) -> Self {
        self.repos.offers = Arc::new(repo);
        self
    }

    pub fn template_repo(mut self, repo: impl PolicyTemplateRepoTrait + 'static) -> Self {
        self.repos.templates = Arc::new(repo);
        self
    }

    /// No resource is governed: every DSP request reads the policies, and finds none.
    fn ungoverned() -> MockGovernanceRepoTrait {
        let mut repo = MockGovernanceRepoTrait::new();
        repo.expect_all().returning(|| Ok(Vec::new()));
        repo.expect_of_resources().returning(|_| Ok(Vec::new()));
        repo
    }

    /// No catalog adds clauses to the offers below it.
    fn without_clauses() -> MockClauseRepoTrait {
        let mut repo = MockClauseRepoTrait::new();
        repo.expect_of_catalogs().returning(|_| Ok(Vec::new()));
        repo
    }

    /// Nothing projected yet; queuing a projection succeeds.
    fn unprojected() -> MockAuthOutboxRepoTrait {
        let mut repo = MockAuthOutboxRepoTrait::new();
        repo.expect_requirements()
            .returning(|_| Ok(Default::default()));
        repo.expect_enqueue().returning(|id, requirements| {
            Ok(AuthProjection {
                resource_id: id.to_string(),
                requirements: requirements.to_vec(),
                version: 1,
                attempts: 0,
                next_attempt_at: chrono::Utc::now(),
                sent_at: None,
            })
        });
        repo
    }

    pub fn auth_outbox_repo(mut self, repo: impl AuthOutboxRepoTrait + 'static) -> Self {
        self.repos.outbox = Arc::new(repo);
        self
    }

    pub fn governance_repo(mut self, repo: impl GovernanceRepoTrait + 'static) -> Self {
        self.repos.governance = Arc::new(repo);
        self
    }

    pub fn clause_repo(mut self, repo: impl ClauseRepoTrait + 'static) -> Self {
        self.repos.clauses = Arc::new(repo);
        self
    }

    pub fn schema_repo(mut self, repo: impl SchemaRepoTrait + 'static) -> Self {
        self.repos.schemas = Arc::new(repo);
        self
    }

    pub fn schemas(mut self, service: impl SchemaServiceTrait + 'static) -> Self {
        self.schemas = Some(Arc::new(service));
        self
    }

    pub fn cache(mut self, cache: impl CatalogCacheTrait + 'static) -> Self {
        self.cache = Arc::new(cache);
        self
    }

    pub fn units(mut self, units: impl UnitOfWorkFactoryTrait + 'static) -> Self {
        self.units = Arc::new(units);
        self
    }

    /// The `catalog` section, from its YAML shape.
    pub fn section(mut self, section: serde_json::Value) -> Self {
        self.section = serde_json::from_value(section).unwrap();
        self
    }

    pub fn grants(mut self, grants: impl GrantsFacadeTrait + 'static) -> Self {
        self.grants = Arc::new(grants);
        self
    }

    pub fn mates(mut self, mates: impl ParticipantsFacadeTrait + 'static) -> Self {
        self.mates = Arc::new(mates);
        self
    }

    /// Configures a mock auth registry facade and keeps the real `RegistryService` active.
    pub fn auth_registry(mut self, registry: impl RegistryFacadeTrait + 'static) -> Self {
        self.auth_registry = Some(Arc::new(registry));
        self
    }

    pub fn resources(mut self, service: impl ResourceServiceTrait + 'static) -> Self {
        self.resources = Some(Arc::new(service));
        self
    }

    pub fn closures(mut self, service: impl ClosureServiceTrait + 'static) -> Self {
        self.closures = Some(Arc::new(service));
        self
    }

    pub fn offers(mut self, service: impl OdrlPolicyServiceTrait + 'static) -> Self {
        self.offers = Some(Arc::new(service));
        self
    }

    pub fn templates(mut self, service: impl PolicyTemplateServiceTrait + 'static) -> Self {
        self.templates = Some(Arc::new(service));
        self
    }

    pub fn composition(mut self, service: impl PolicyCompositionServiceTrait + 'static) -> Self {
        self.composition = Some(Arc::new(service));
        self
    }

    pub fn doctor(mut self, service: impl DoctorServiceTrait + 'static) -> Self {
        self.doctor = Some(Arc::new(service));
        self
    }

    pub fn projections(mut self, service: impl ProjectionServiceTrait + 'static) -> Self {
        self.projections = Some(Arc::new(service));
        self
    }

    pub fn imports(mut self, service: impl CatalogImportServiceTrait + 'static) -> Self {
        self.imports = Some(Arc::new(service));
        self
    }

    pub fn build(self) -> Arc<AppContext> {
        let use_real_registry = self.auth_registry.is_some();
        let ports = AgentPorts {
            auth: AuthPorts {
                participants: self.mates,
                grants: self.grants,
                registry: self
                    .auth_registry
                    .unwrap_or_else(|| Arc::new(MockRegistryFacadeTrait::new())),
            },
            transfer_guard: None,
        };
        let mut extensions = TestExtensions::frozen();
        if let Some(source) = self.credentials {
            extensions = extensions.with_credentials(source);
        }
        let ctx = AppContext::with_units(
            catalog_config_fixture(&self.section),
            Arc::new(self.repos),
            self.cache,
            Arc::new(NoopEventSink),
            ports,
            CatalogPolicy::of(&extensions),
            Arc::new(StubTokenValidator),
            self.units,
        );
        let mut services = CatalogServices::own(&ctx);
        if !use_real_registry {
            // Writes notify auth's registry; the tests here do not inspect those calls.
            let mut registry = MockRegistryServiceTrait::new();
            registry.expect_resync().return_const(());
            registry.expect_sync_saved().return_const(());
            registry.expect_sync_deleted().return_const(());
            registry.expect_project().returning(|_| Ok(()));
            registry.expect_sync_imported().return_const(());
            services.registry = Arc::new(registry);
        }
        if let Some(resources) = self.resources {
            services.override_resources(resources);
        }
        if let Some(closures) = self.closures {
            services.closures = closures;
        }
        if let Some(offers) = self.offers {
            services.override_offers(offers);
        }
        if let Some(templates) = self.templates {
            services.templates = templates;
        }
        if let Some(composition) = self.composition {
            services.composition = composition;
        }
        if let Some(doctor) = self.doctor {
            services.doctor = doctor;
        }
        if let Some(projections) = self.projections {
            services.projections = projections;
        }
        if let Some(imports) = self.imports {
            services.imports = imports;
        }
        if let Some(schemas) = self.schemas {
            services.override_schemas(schemas);
        }
        ctx.attach(services);
        ctx.profiles.register(Arc::new(DspProfileAdapter::new()));
        ctx.profiles
            .register(Arc::new(DcatAdapter::<Dcat3>::default()));
        ctx.profiles
            .register(Arc::new(DcatAdapter::<DcatAp>::default()));
        ctx
    }
}

/// The catalog at `http://localhost`, every other agent there too, default `catalog` section.
fn catalog_config_fixture(section: &CatalogConfig) -> Arc<AgentSettings> {
    let http = HostConfig {
        protocol: "http".to_string(),
        host: "localhost".to_string(),
        port: None,
        internal_port: None,
    };
    let address = ApiAddress::new(HostSetConfig { http, grpc: None }, "v1");
    Arc::new(AgentSettings::new(
        &address,
        section,
        &CacheConfig::default(),
    ))
}
