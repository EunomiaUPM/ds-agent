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

//! The gateway on its own: the other agents over HTTP, and its modules.

use async_trait::async_trait;
use common_web::public_refs::PublicRefsModule;
use common_web::well_known::WellKnownModule;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentComposer, RootContext};

use crate::config::AgentConfig;
use crate::setup::{AgentModule, AgentPorts};

/// Standalone gateway: owns no migrations, but validates tokens against the shared DB.
pub struct AgentBoot;

#[async_trait]
impl BootstrapServiceTrait for AgentBoot {
    type Config = AgentConfig;

    fn banner(big_name: &str) -> String {
        common_web::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![]
    }

    async fn compose(config: &AgentConfig, root: &RootContext) -> Outcome<AgentComposer> {
        let settings = config.settings();
        let ports = AgentPorts::remote(config, root);
        let agent = AgentModule::compose(&settings, root);

        let public_refs = PublicRefsModule::new(config.address(), ports.public_resolvers);
        let well_known = WellKnownModule::new(ports.participants, root.validator.clone())?;
        Ok(AgentComposer::new()
            .register(agent)
            .register(public_refs)
            .register(well_known))
    }
}
