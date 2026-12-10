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

use common::config::services::TransferConfig;
use common::config::services::traits::TransferConfigTrait;
use common::extensions::{ExtensionContext, ExtensionsModule};
use common::facades::service_auth::ServiceAuth;
use common::well_known::WellKnownModule;
use dataplane_remote::configured::ConfiguredDataPlanes;
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use policy_engine::remote::grpc::GrpcExtensions;
use ymir_boot::BootstrapServiceTrait;
use ymir_config::traits::{ApiConfigTrait, CommonConfigTrait};
use ymir_http::ssrf::SsrfSafeClient;
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::service_composer::ServiceComposer;
// The built-in OAuth crate is disabled (identity from Keycloak or the static user).
// use oauth::setup::{AdminSeeder, OAuthModule};
use sea_orm_migration::MigrationTrait;
use ymir_core::errors::{Errors, Outcome};

use crate::setup::{TransferAgentModule, TransferPoints, TransferPorts};

/// Standalone transfer agent: its own module; identity comes from the root context.
pub struct TransferBoot;

impl TransferBoot {
    /// Freezes the extension points once, with our engine as the decision point.
    async fn extensions(
        config: &TransferConfig,
        root: &RootContext,
    ) -> Outcome<(FrozenExtensions, TransferPoints)> {
        let sections = serde_json::to_value(config)
            .map_err(|e| Errors::crazy(format!("config does not serialize: {e}")))?;
        let remote = GrpcExtensions::describe(&config.extensions().grpc).await?;
        let configured = ConfiguredDataPlanes::declare(&config.extensions().dataplanes).await?;
        FrozenExtensions::freeze_remote(
            ExtensionContext::new(Arc::new(root.clone()), sections),
            config.extensions().clone(),
            remote,
            |tables| Arc::new(PolicyEngine::new(tables)),
            |freezer| TransferPoints::freeze(freezer, configured),
        )
    }
}

#[async_trait::async_trait]
impl BootstrapServiceTrait for TransferBoot {
    type Config = TransferConfig;

    fn banner(big_name: &str) -> String {
        common::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        // [OAuthModule::migrations(), TransferAgentModule::migrations()]
        //     .into_iter()
        //     .flatten()
        //     .collect()
        TransferAgentModule::migrations()
    }

    async fn compose(config: &TransferConfig, root: &RootContext) -> Outcome<ServiceComposer> {
        // The deployment's services reach each other's guarded routes as the system user.
        let root = &root.clone().with_service_token(ServiceAuth::secret())?;
        // Discovery, schema and JSON-LD context fetches follow the transfer egress policy.
        SsrfSafeClient::configure_global(config.proxy_allow_private_egress());
        let pipeline = events::EventsModule::build_standalone_pipeline(root, None)?;
        let (extensions, points) = Self::extensions(config, root).await?;
        let ports =
            TransferPorts::remote(config, root, pipeline.sink.clone(), &extensions, &points)
                .await?;
        Ok(ServiceComposer::new()
            // .register(OAuthModule::compose(config.common(), root, None))
            .register(TransferAgentModule::compose(
                config,
                root,
                pipeline.sink,
                &ports,
                &extensions,
            )?)
            .register(ExtensionsModule::new(
                extensions.catalogue.clone(),
                &format!(
                    "{}/{}",
                    config.common().get_api_version(),
                    crate::SERVICE_NAME
                ),
                root.validator.clone(),
            ))
            .register(events::StandaloneEventsModule::new(pipeline.workers))
            .register(WellKnownModule::new(
                config.common(),
                Some(ports.auth.mates.clone()),
                root.validator.clone(),
            )?))
    }

    // The OAuth admin seeder went with the built-in OAuth crate.
    // async fn seeders(
    //     config: &TransferConfig,
    //     root: &RootContext,
    // ) -> Outcome<Vec<Box<dyn BootSeeder>>> {
    //     Ok(vec![Box::new(AdminSeeder::new(
    //         root.db.clone(),
    //         config.common(),
    //     ))])
    // }
}
