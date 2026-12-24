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

//! What the gateway uses: config, reverse proxy, discovery client and token validator.

use std::sync::Arc;
use std::time::Duration;

use ymir_client::SsrfSafeClient;
use ymir_module_loader::RootContext;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::config::AgentSettings;
use crate::proxy::HttpProxyDispatcher;

/// The gateway's context; its router keeps it whole.
pub struct AppContext {
    pub config: Arc<AgentSettings>,
    pub oauth_validator: Option<Arc<dyn OauthTokenValidatorTrait>>,
    pub proxy: Arc<HttpProxyDispatcher>,
    pub discovery_client: Arc<SsrfSafeClient>,
}

impl AppContext {
    const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(15);

    pub fn build(settings: &AgentSettings, root: &RootContext) -> Arc<Self> {
        Arc::new(Self::new(settings.clone(), Some(root.validator.clone())))
    }

    /// Without a validator the discovery helpers stay unguarded; meant for tests.
    pub fn new(
        settings: AgentSettings,
        oauth_validator: Option<Arc<dyn OauthTokenValidatorTrait>>,
    ) -> Self {
        let proxy = Arc::new(HttpProxyDispatcher::new(settings.clone()));
        let discovery_client = Arc::new(SsrfSafeClient::new(
            settings.discovery_allow_private_egress(),
            false,
            Self::DISCOVERY_TIMEOUT,
        ));
        Self {
            config: Arc::new(settings),
            oauth_validator,
            proxy,
            discovery_client,
        }
    }
}
