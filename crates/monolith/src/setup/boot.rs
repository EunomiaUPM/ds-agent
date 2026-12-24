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

//! Every agent in one process, on its own: the agents, and the modules the process serves for all.

use async_trait::async_trait;
use common_web::public_refs::PublicRefsModule;
use common_web::well_known::WellKnownModule;
use sea_orm_migration::MigrationTrait;
use ymir_boot::BootstrapServiceTrait;
use ymir_cache::entity::CacheBackend;
use ymir_client::SsrfSafeClient;
use ymir_core::config::address::AddressConfigTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentComposer, BootSeeder, RedisCacheFlush, RootContext};

use crate::setup::composition::AgentModule;
use crate::AgentConfig;

/// The monolith, over one database.
pub struct AgentBoot;

#[async_trait]
impl BootstrapServiceTrait for AgentBoot {
    type Config = AgentConfig;

    const MIGRATION_TABLE: &'static str = "seaql_ds_agent_migrations";

    fn banner(big_name: &str) -> String {
        common_web::info_banner::banner(big_name)
    }

    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        AgentModule::migrations()
    }

    async fn compose(config: &AgentConfig, root: &RootContext) -> Outcome<AgentComposer> {
        // Discovery, schema and JSON-LD context fetches follow the transfer egress policy.
        SsrfSafeClient::configure_global(config.proxy().get().allow_private_egress);

        let agent = AgentModule::compose(config, root).await?;

        let ports = agent.auth_ports();
        let public_refs = PublicRefsModule::new(config.address(), agent.public_resolvers());
        let well_known = WellKnownModule::new(ports.participants.clone(), root.validator.clone())?;
        Ok(AgentComposer::new()
            .register(agent)
            .register(public_refs)
            .register(well_known))
    }

    /// Infrastructure only, straight to the DB; module seeders come from the composed graph.
    /// The Redis flush only runs when the cache is Redis.
    async fn seeders(
        config: &AgentConfig,
        root: &RootContext,
    ) -> Outcome<Vec<Box<dyn BootSeeder>>> {
        let mut seeders: Vec<Box<dyn BootSeeder>> = Vec::new();
        let cache = config.cache();
        if cache.backend == CacheBackend::Redis {
            let secrets = root.cache_secrets().await;
            seeders.push(Box::new(RedisCacheFlush::new(
                cache.redis_url(secrets.as_ref()),
            )));
        }
        Ok(seeders)
    }
}
