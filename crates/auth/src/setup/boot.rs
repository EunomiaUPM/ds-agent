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

use crate::setup::composition::AuthModule;
use common::config::services::SsiAuthConfig;
use common::facades::service_auth::ServiceAuth;
use common::well_known::WellKnownModule;
use events::{EventsModule, StandaloneEventsModule};
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_config::traits::CommonConfigTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::service_composer::ServiceComposer;

/// Standalone SSI auth agent: wallet, GNAP gatekeeper, verifier and issuer.
pub struct AuthBoot;

#[async_trait::async_trait]
impl BootstrapServiceTrait for AuthBoot {
    type Config = SsiAuthConfig;

    fn banner(big_name: &str) -> String {
        common::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        AuthModule::migrations()
    }

    async fn compose(config: &SsiAuthConfig, root: &RootContext) -> Outcome<ServiceComposer> {
        // The deployment's services reach each other's guarded routes as the system user.
        let root = &root.clone().with_service_token(ServiceAuth::secret())?;
        let pipeline = EventsModule::build_standalone_pipeline(root, None)?;
        let auth = AuthModule::compose(config, root, pipeline.sink).await?;
        let ports = auth.local_ports();
        Ok(ServiceComposer::new()
            .register(StandaloneEventsModule::new(pipeline.workers))
            .register(auth)
            .register(WellKnownModule::new(
                config.common(),
                Some(ports.mates.clone()),
                root.validator.clone(),
            )?))
    }
}
