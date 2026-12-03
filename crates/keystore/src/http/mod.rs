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

pub mod config;
pub mod parameters;
pub mod secrets;

use std::sync::Arc;

use crate::services::config::ConfigStore;
use crate::services::parameters::ParameterStore;
use crate::services::secrets::SecretStore;
use axum::Router;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;
use common::routes::keystore as routes;

pub struct KeystoreRouter {
    parameters: Arc<dyn ParameterStore<serde_json::Value>>,
    secrets: Arc<dyn SecretStore>,
    config: Arc<dyn ConfigStore>,
    validator: Arc<dyn OauthTokenValidatorTrait>,
}

impl KeystoreRouter {
    pub fn new(
        parameters: Arc<dyn ParameterStore<serde_json::Value>>,
        secrets: Arc<dyn SecretStore>,
        config: Arc<dyn ConfigStore>,
        validator: Arc<dyn OauthTokenValidatorTrait>,
    ) -> Self {
        Self {
            parameters,
            secrets,
            config,
            validator,
        }
    }

    pub fn router(self) -> Router {
        let parameters_router = parameters::ParameterRouter::new(self.parameters).router();
        let secrets_router = secrets::SecretRouter::new(self.secrets).router();
        let config_router = config::ConfigRouter::new(self.config).router();

        Router::new()
            .nest(routes::parameters::PREFIX, parameters_router)
            .nest(routes::secrets::PREFIX, secrets_router)
            .nest(routes::config::PREFIX, config_router)
            .route_layer(axum::middleware::from_fn_with_state(
                self.validator,
                ymir_oauth::OauthHttpMiddleware::run,
            ))
    }
}
