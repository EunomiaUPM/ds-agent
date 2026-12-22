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
use common_web::well_known::WellKnownModule;
use dataplane_remote::configured::ConfiguredDataPlanes;
use events::StandaloneEventsModule;
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use policy_engine::remote::grpc::GrpcExtensions;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_client::SsrfSafeClient;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::{Errors, Outcome};
use ymir_module_loader::{AgentComposer, RootContext};

use super::{TransferAgentModule, TransferPoints, TransferPorts};
use crate::config::TransferAgentConfig;

/// Standalone transfer agent: its own module; identity comes from the root context.
pub struct TransferBoot;

impl TransferBoot {
    /// Freezes the extension points once, with our engine as the decision point.
    async fn extensions(
        config: &TransferAgentConfig,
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

#[async_trait]
impl BootstrapServiceTrait for TransferBoot {
    type Config = TransferAgentConfig;

    fn banner(big_name: &str) -> String {
        common_web::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        let mut migrations = TransferAgentModule::migrations();
        migrations.extend(policy_store::PolicyStoreMigrations::all());
        migrations
    }

    /// Its own events pipeline; the remote facades read the service token from the vault.
    async fn compose(config: &TransferAgentConfig, root: &RootContext) -> Outcome<AgentComposer> {
        // Discovery, schema and JSON-LD context fetches follow the transfer egress policy.
        SsrfSafeClient::configure_global(config.proxy().get().allow_private_egress);
        let events = StandaloneEventsModule::compose(config)?;
        let (extensions, points) = Self::extensions(config, root).await?;
        let ports =
            TransferPorts::remote(config, root, events.event_sink(), &extensions, &points).await?;
        let agent = TransferAgentModule::compose(
            &config.settings(),
            root,
            events.event_sink(),
            &ports,
            &extensions,
        )?;
        let extensions_module = ExtensionsModule::new(
            extensions.catalogue.clone(),
            &format!("{}/{}", config.api_path(), crate::SERVICE_NAME),
            root.validator.clone(),
        );
        let well_known =
            WellKnownModule::new(ports.auth.participants.clone(), root.validator.clone())?;
        Ok(AgentComposer::new()
            .register(agent)
            .register(extensions_module)
            .register(events)
            .register(well_known))
    }
}
