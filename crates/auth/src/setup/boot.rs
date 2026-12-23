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
use common_web::well_known::WellKnownModule;
use events::StandaloneEventsModule;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::Outcome;
use ymir_core::utils::read;
use ymir_module_loader::{AgentComposer, RootContext};

use super::AuthModule;
use crate::config::AuthAgentConfig;

/// The GNAP client class it presents itself with (RFC 9635 §2.3): this software, whoever it works for.
const CLASS_ID: &str = "eunomia-auth";

/// Standalone auth agent: wallet, GNAP gatekeeper, verifier and issuer.
pub struct AuthBoot;

#[async_trait]
impl BootstrapServiceTrait for AuthBoot {
    type Config = AuthAgentConfig;

    fn banner(big_name: &str) -> String {
        common_web::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        AuthModule::migrations()
    }

    /// Its own events pipeline, without a local bus; the well-known routes over its participants.
    async fn compose(config: &AuthAgentConfig, root: &RootContext) -> Outcome<AgentComposer> {
        let events = StandaloneEventsModule::compose(config)?;
        let openapi = read(config.openapi_path())?;
        let auth = AuthModule::compose(
            config.address(),
            CLASS_ID,
            config.auth(),
            openapi,
            root,
            events.event_sink(),
        )
        .await?;
        let participants = auth.local_ports().participants;
        let well_known = WellKnownModule::new(participants, root.validator.clone())?;
        Ok(AgentComposer::new()
            .register(events)
            .register(auth)
            .register(well_known))
    }
}
