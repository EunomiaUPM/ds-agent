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

//! Catalog agent as a composable module: management API, DSP catalog, the profile modules, the
//! connector and the seeders of the connector's own records, all over one `AppContext`.

use std::sync::Arc;

use axum::Router;
use common_access::facades::catalog::CatalogFacadeTrait;
use common_web::public_refs::PublicResolverTrait;
use common_workers::PeriodicWorker;
use connector::{ConnectorModule, ConnectorPorts};
use connector_api::ConnectorInstanceFacadeTrait;
use events::EventSinkTrait;
use policy_api::setup::FrozenExtensions;
use sea_orm_migration::MigrationTrait;
use tonic::service::RoutesBuilder;
use ymir_core::config::address::{HostSetConfigTrait, Transport};
use ymir_core::errors::Outcome;
use ymir_module_loader::{
    AgentModuleTrait, BackgroundWorker, BootSeeder, ModuleGroup, RootContext,
};

use crate::cache::CatalogCacheFactory;
use crate::config::AgentSettings;
use crate::data::sea_orm::migrations::CatalogMigrations;
use crate::facades::{CatalogLocalFacade, CatalogPublicResolver};
use crate::profiles::dcat3::Dcat3ProfileModule;
use crate::profiles::dcat_ap::DcatApProfileModule;
use crate::profiles::dsp::DspProfileModule;
use crate::profiles::ProfileModules;
use crate::protocols::dsp::setup::DspModule;
use crate::setup::admin_module::AdminModule;
use crate::setup::context::{AppContext, CatalogPolicy};
use crate::setup::ports::AgentPorts;
use crate::setup::seeders::{MainCatalogProvisioner, PolicyTemplateLoader, RegistrySync};
use crate::workers::AuthOutbox;
use crate::SERVICE_NAME;

/// Catalog agent as a module: management API, DSP catalog, profiles and the connector.
pub struct AgentModule {
    ctx: Arc<AppContext>,
    modules: ModuleGroup,
    facade: Arc<dyn CatalogFacadeTrait>,
    connectors: Arc<dyn ConnectorInstanceFacadeTrait>,
}

impl AgentModule {
    pub async fn compose(
        settings: &AgentSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &AgentPorts,
        extensions: &FrozenExtensions,
    ) -> Outcome<Self> {
        // The context, first: the connector it mounts reads the catalog.
        let secrets = root.cache_secrets().await;
        let agent = settings.address().hosts.url(Transport::Http);
        let cache =
            CatalogCacheFactory::from_config(&agent, settings.cache(), secrets.as_ref()).await?;
        let policy = CatalogPolicy::of(extensions);
        let ctx = AppContext::build(settings, root, events.clone(), ports.clone(), cache, policy);

        // What it mounts.
        let facade: Arc<dyn CatalogFacadeTrait> = Arc::new(CatalogLocalFacade::new(ctx.clone()));
        let connector_ports = ConnectorPorts {
            catalog: facade.clone(),
            transfer_guard: ports.transfer_guard.clone(),
        };
        let connector =
            ConnectorModule::compose(&settings.connector(), root, events, &connector_ports);
        let connectors = connector.facade();

        // The doors. A new profile is one more module here: its routes mount and the doctor sees it.
        let profiles = ProfileModules::new(ctx.clone())
            .register(DspProfileModule::default())
            .register(Dcat3ProfileModule::default())
            .register(DcatApProfileModule::default());
        let modules = ModuleGroup::new(SERVICE_NAME)
            .register(DspModule::compose(ctx.clone())?)
            .register(AdminModule::new(ctx.clone()))
            .register(profiles)
            .register(connector);
        Ok(Self {
            ctx,
            modules,
            facade,
            connectors,
        })
    }

    /// The catalog's public references, for the process's `PublicRefsModule`.
    pub fn public_resolver(&self) -> Arc<dyn PublicResolverTrait> {
        Arc::new(CatalogPublicResolver::new(self.ctx.clone()))
    }

    /// The catalog's published contract, for the agents of the process.
    pub fn facade(&self) -> Arc<dyn CatalogFacadeTrait> {
        self.facade.clone()
    }

    /// The instances of the connector it hosts, for the agents of the process.
    pub fn connector_facade(&self) -> Arc<dyn ConnectorInstanceFacadeTrait> {
        self.connectors.clone()
    }

    /// Catalog then connector, the FK order the monolith relies on.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        [CatalogMigrations::all(), ConnectorModule::migrations()]
            .into_iter()
            .flatten()
            .collect()
    }
}

impl AgentModuleTrait for AgentModule {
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

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        let mut workers = self.modules.workers();
        let outbox = AuthOutbox::new(self.ctx.registry().clone());
        workers.push(Box::new(PeriodicWorker::new(outbox)));
        workers
    }

    /// The connector's main catalog and the policy template library, on the services
    /// in-process, as the root: both are the connector's and public.
    fn seeders(&self) -> Vec<Box<dyn BootSeeder>> {
        let mut seeders: Vec<Box<dyn BootSeeder>> = vec![
            Box::new(MainCatalogProvisioner::new(self.ctx.clone())),
            Box::new(PolicyTemplateLoader::new(
                self.ctx.clone(),
                self.ctx.config.policy_templates_folder().to_string(),
            )),
            Box::new(RegistrySync::new(self.ctx.clone())),
        ];
        seeders.extend(self.modules.seeders());
        seeders
    }
}
