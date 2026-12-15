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

use common::config::services::CatalogConfig;
use common::extensions::{ExtensionContext, ExtensionsModule};
use common::facades::service_auth::ServiceAuth;
use common::public_refs::PublicRefsModule;
use common::well_known::WellKnownModule;
use policy_api::setup::FrozenExtensions;
use policy_engine::remote::grpc::GrpcExtensions;
use policy_engine::PolicyEngine;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_config::traits::{ApiConfigTrait, CommonConfigTrait};
use ymir_core::errors::{Errors, Outcome};
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::service_composer::ServiceComposer;

use crate::setup::{CatalogAgentModule, CatalogPorts};

/// Standalone catalog agent; its module seeds the main catalog and policy templates.
pub struct CatalogAgentBoot;

impl CatalogAgentBoot {
    /// Freezes the extension points once, with our engine.
    async fn extensions(config: &CatalogConfig, root: &RootContext) -> Outcome<FrozenExtensions> {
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
        .with_max_duration(&config.agreement_limits().max_duration)
    }
}

#[async_trait::async_trait]
impl BootstrapServiceTrait for CatalogAgentBoot {
    type Config = CatalogConfig;

    fn banner(big_name: &str) -> String {
        common::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        CatalogAgentModule::migrations()
    }

    async fn compose(config: &CatalogConfig, root: &RootContext) -> Outcome<ServiceComposer> {
        // The deployment's services reach each other's guarded routes as the system user.
        let root = &root.clone().with_service_token(ServiceAuth::secret())?;
        let ports = CatalogPorts::remote(config, root);
        let pipeline = events::EventsModule::build_standalone_pipeline(root, None)?;
        let extensions = Self::extensions(config, root).await?;
        let agent =
            CatalogAgentModule::compose(config, root, pipeline.sink, &ports, &extensions).await?;
        let public_refs = PublicRefsModule::new(config.common(), vec![agent.public_resolver()]);
        Ok(ServiceComposer::new()
            .register(agent)
            .register(events::StandaloneEventsModule::new(pipeline.workers))
            .register(public_refs)
            .register(ExtensionsModule::new(
                extensions.catalogue.clone(),
                &format!(
                    "{}/{}",
                    config.common().get_api_version(),
                    crate::SERVICE_NAME
                ),
                root.validator.clone(),
            ))
            .register(WellKnownModule::new(
                config.common(),
                Some(ports.auth.mates.clone()),
                root.validator.clone(),
            )?))
    }
}
