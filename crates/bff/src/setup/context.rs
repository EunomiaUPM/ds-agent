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
use std::time::Duration;

use common::config::services::traits::GatewayConfigTrait;
use common::config::services::GatewayConfig;
use ymir_http::ssrf::SsrfSafeClient;
use ymir_module_loader::root_context::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::proxy::HttpProxyDispatcher;

/// Configuration, reverse proxy, discovery client and, when a database is available, the OAuth validator.
#[derive(Clone)]
pub struct AppContext {
    pub config: GatewayConfig,
    pub oauth_validator: Option<Arc<dyn OauthTokenValidatorTrait>>,
    pub proxy: Arc<HttpProxyDispatcher>,
    pub discovery_client: Arc<SsrfSafeClient>,
}

impl AppContext {
    const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(15);
}

impl AppContext {
    /// Wires the proxy dispatcher and the frontend settings from `config`.
    pub fn build(config: &GatewayConfig, root: &RootContext) -> Self {
        Self::new(config.clone(), Some(root.validator.clone()))
    }

    /// Without a validator the discovery helpers stay unguarded; meant for tests.
    pub fn new(
        config: GatewayConfig,
        oauth_validator: Option<Arc<dyn OauthTokenValidatorTrait>>,
    ) -> Self {
        let proxy = Arc::new(HttpProxyDispatcher::new(config.clone()));
        let discovery_client = Arc::new(SsrfSafeClient::new(
            config.discovery_allow_private_egress(),
            false,
            Self::DISCOVERY_TIMEOUT,
        ));
        Self {
            config,
            oauth_validator,
            proxy,
            discovery_client,
        }
    }
}
