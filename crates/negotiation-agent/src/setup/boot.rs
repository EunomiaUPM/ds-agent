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

use common::config::services::ContractsConfig;
use common::public_refs::PublicRefsModule;
use common::well_known::WellKnownModule;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_config::traits::CommonConfigTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::service_composer::ServiceComposer;

use crate::setup::{NegotiationAgentModule, NegotiationPorts};

/// Standalone negotiation agent.
pub struct NegotiationAgentBoot;

#[async_trait::async_trait]
impl BootstrapServiceTrait for NegotiationAgentBoot {
    type Config = ContractsConfig;

    fn banner(big_name: &str) -> String {
        common::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        NegotiationAgentModule::migrations()
    }

    async fn compose(config: &ContractsConfig, root: &RootContext) -> Outcome<ServiceComposer> {
        let ports = NegotiationPorts::remote(config, root);
        let pipeline = events::EventsModule::build_standalone_pipeline(root, None)?;
        let agent = NegotiationAgentModule::compose(config, root, pipeline.sink, &ports).await?;
        let public_refs = PublicRefsModule::new(config.common(), vec![agent.public_resolver()]);
        Ok(ServiceComposer::new()
            .register(agent)
            .register(events::StandaloneEventsModule::new(pipeline.workers))
            .register(public_refs)
            .register(WellKnownModule::new(
                config.common(),
                Some(ports.auth.mates.clone()),
                root.validator.clone(),
            )?))
    }
}
