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

use common::config::services::traits::TransferConfigTrait;
use common::config::types::cache::CacheType;
use common::config::types::traits::CacheConfigTrait;
use common::config::ApplicationConfig;
use common::facades::service_auth::ServiceAuth;
use common::public_refs::PublicRefsModule;
use common::well_known::WellKnownModule;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_config::traits::CommonConfigTrait;
use ymir_core::errors::Outcome;
use ymir_http::ssrf::SsrfSafeClient;
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::seeders::{BootSeeder, RedisCacheFlush};
use ymir_module_loader::service_composer::ServiceComposer;

use crate::setup::composition::MonolithModule;

/// Every agent in one process, behind one composer and one database.
pub struct CoreBoot;

#[async_trait::async_trait]
impl BootstrapServiceTrait for CoreBoot {
    type Config = ApplicationConfig;

    fn banner(big_name: &str) -> String {
        common::info_banner::banner(big_name)
    }

    const MIGRATION_TABLE: &'static str = "seaql_ds_agent_migrations";

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        MonolithModule::migrations()
    }

    async fn compose(config: &ApplicationConfig, root: &RootContext) -> Outcome<ServiceComposer> {
        // The deployment's services reach each other's guarded routes as the system user.
        let root = &root.clone().with_service_token(ServiceAuth::secret())?;
        // Discovery, schema and JSON-LD context fetches follow the transfer egress policy.
        if let Ok(transfer) = config.transfer() {
            SsrfSafeClient::configure_global(transfer.proxy_allow_private_egress());
        }
        let monolith = MonolithModule::compose(config, root).await?;
        let ports = monolith.auth_ports();
        let public_refs = PublicRefsModule::new(config.common(), monolith.public_resolvers());
        Ok(ServiceComposer::new()
            .register(monolith)
            .register(public_refs)
            .register(WellKnownModule::new(
                config.common(),
                Some(ports.mates.clone()),
                root.validator.clone(),
            )?))
    }

    /// Infrastructure only, straight to the DB; module seeders come from the composed graph.
    /// The Redis flush only runs when the cache is Redis.
    async fn seeders(
        config: &ApplicationConfig,
        _root: &RootContext,
    ) -> Outcome<Vec<Box<dyn BootSeeder>>> {
        let mut seeders: Vec<Box<dyn BootSeeder>> = Vec::new();
        if matches!(
            config.monolith().cache_config().cache_type,
            CacheType::Redis
        ) {
            seeders.push(Box::new(RedisCacheFlush::new(
                config.monolith().get_full_cache_url()?,
            )));
        }
        // seeders.push(Box::new(AdminSeeder::new(root.db.clone(), config.common())));
        Ok(seeders)
    }
}
