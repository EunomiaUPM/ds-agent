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

use async_trait::async_trait;
use common_extensions::ExtensionsModule;
use common_web::public_refs::PublicRefsModule;
use common_web::well_known::WellKnownModule;
use events::StandaloneEventsModule;
use policy_engine::{EngineSettings, PolicyEngine};
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentComposer, RootContext};

use super::{AgentModule, AgentPorts};
use crate::config::AgentConfig;

/// Standalone catalog agent; its module seeds the main catalog and the policy templates.
pub struct AgentBoot;

#[async_trait]
impl BootstrapServiceTrait for AgentBoot {
    type Config = AgentConfig;

    fn banner(big_name: &str) -> String {
        common_web::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        AgentModule::migrations()
    }

    async fn compose(config: &AgentConfig, root: &RootContext) -> Outcome<AgentComposer> {
        let settings = config.settings();
        let events = StandaloneEventsModule::compose(config)?;
        let engine = EngineSettings::new(config, config.extensions())?;
        let extensions = PolicyEngine::compose(&engine, root)
            .await?
            .with_max_duration(&config.agreements().max_duration)?;
        let ports = AgentPorts::remote(config, root);
        let agent =
            AgentModule::compose(&settings, root, events.event_sink(), &ports, &extensions).await?;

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
