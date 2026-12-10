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

//! The keystore as a module: `ymir-keystore` plus the application config under `/config`.

use std::sync::Arc;

use crate::data::config::ConfigPassthroughRepo;
use crate::http::config::ConfigRouter;
use crate::services::config::config::ConfigStoreImpl;
use common::config::ApplicationConfig;
use common::config::live::AgentLive;
use common::routes::keystore as routes;
use events::EventSinkTrait;
use sea_orm_migration::MigrationTrait;
use ymir_keystore::LiveConfig;
use ymir_keystore::{ParameterStore, SecretStore};
use ymir_module_loader::root_context::RootContext;

/// Builds ymir's keystore module with this agent's config passthrough.
pub struct KeystoreModule;

impl KeystoreModule {
    /// Parameters and secrets under `{api}/keystore`, the config under `{api}/keystore/config` and
    /// the runtime config under `{api}/keystore/live`.
    pub fn compose(
        config: &ApplicationConfig,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
    ) -> ymir_keystore::KeystoreModule {
        let (parameter_store, secret_store) = Self::build_stores(root, events);
        Self::compose_with_stores(config, root, parameter_store, secret_store)
    }

    /// Composes the keystore module reusing pre-built parameter and secret stores.
    pub fn compose_with_stores(
        config: &ApplicationConfig,
        root: &RootContext,
        parameter_store: Arc<dyn ParameterStore<serde_json::Value>>,
        secret_store: Arc<dyn SecretStore>,
    ) -> ymir_keystore::KeystoreModule {
        let config_svc = Arc::new(ConfigStoreImpl::new(Arc::new(ConfigPassthroughRepo::new(
            Arc::new(config.clone()),
        ))));
        let module = ymir_keystore::KeystoreModule::compose_with_stores(
            config,
            root,
            parameter_store,
            secret_store,
        )
        .with_routes(
            routes::config::PREFIX,
            ConfigRouter::new(config_svc).router(),
        );
        // The runtime config, when the process installed one (the monolith does).
        match AgentLive::installed() {
            Some(live) => {
                let live = LiveConfig::new(live, module.parameter_store(), AgentLive::validate);
                module.with_routes(ymir_keystore::routes::live::PREFIX, live.router())
            }
            None => module,
        }
    }

    /// Parameter and secret stores alone, for crates that read the keystore in-process.
    pub fn build_stores(
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
    ) -> (
        Arc<dyn ParameterStore<serde_json::Value>>,
        Arc<dyn SecretStore>,
    ) {
        ymir_keystore::KeystoreModule::build_stores(root, events)
    }

    /// Static, so the hosting agent's migrator can list them.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        ymir_keystore::KeystoreModule::migrations()
    }
}
