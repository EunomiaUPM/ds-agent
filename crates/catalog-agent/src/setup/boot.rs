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

use std::sync::Arc;

use async_trait::async_trait;
use common_extensions::{ExtensionContext, ExtensionsModule};
use common_web::public_refs::PublicRefsModule;
use common_web::well_known::WellKnownModule;
use events::StandaloneEventsModule;
use policy_api::setup::FrozenExtensions;
use policy_engine::remote::grpc::GrpcExtensions;
use policy_engine::PolicyEngine;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::{Errors, Outcome};
use ymir_module_loader::config::ConnectionConfigTrait;
use ymir_module_loader::{AgentComposer, RootContext};

use super::{CatalogAgentModule, CatalogPorts};
use crate::config::CatalogAgentConfig;

/// Standalone catalog agent; its module seeds the main catalog and policy templates.
pub struct CatalogAgentBoot;

impl CatalogAgentBoot {
    /// Freezes the extension points once, with our engine.
    async fn extensions(
        config: &CatalogAgentConfig,
        root: &RootContext,
    ) -> Outcome<FrozenExtensions> {
        let sections = serde_json::to_value(config)
            .map_err(|e| Errors::crazy(format!("config does not serialize: {e}")))?;
        let remote = GrpcExtensions::describe(&config.extensions().grpc).await?;
        FrozenExtensions::freeze_remote(
            ExtensionContext::new(Arc::new(root.clone()), sections),
            config.extensions().clone(),
            remote,
            |tables| Arc::new(PolicyEngine::new(tables)),
            |_| (),
        )?
        .0
        .with_max_duration(&config.agreements().max_duration)
    }
}

#[async_trait]
impl BootstrapServiceTrait for CatalogAgentBoot {
    type Config = CatalogAgentConfig;

    fn banner(big_name: &str) -> String {
        common_web::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        CatalogAgentModule::migrations()
    }

    /// Its own events pipeline; the remote facades read the service token from the vault.
    async fn compose(config: &CatalogAgentConfig, root: &RootContext) -> Outcome<AgentComposer> {
        let settings = config.settings();
        let ports = CatalogPorts::remote(settings.auth(), config.connection().is_prod, root);
        let events = StandaloneEventsModule::compose(config)?;
        let extensions = Self::extensions(config, root).await?;
        let agent = CatalogAgentModule::compose(
            &settings,
            config.cache(),
            root,
            events.event_sink(),
            &ports,
            &extensions,
        )
        .await?;
        let public_refs = PublicRefsModule::new(config.address(), vec![agent.public_resolver()]);
        let extensions_module = ExtensionsModule::new(
            extensions.catalogue.clone(),
            &format!("{}/{}", config.api_path(), crate::SERVICE_NAME),
            root.validator.clone(),
        );
        let well_known =
            WellKnownModule::new(ports.auth.participants.clone(), root.validator.clone())?;
        Ok(AgentComposer::new()
            .register(agent)
            .register(events)
            .register(public_refs)
            .register(extensions_module)
            .register(well_known))
    }
}
