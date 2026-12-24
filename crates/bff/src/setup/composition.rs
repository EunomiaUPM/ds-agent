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

//! The gateway as a module: its context and its door, the admin app with the proxy to every agent.

use std::sync::Arc;

use axum::Router;
use ymir_module_loader::{AgentModuleTrait, RootContext};

use crate::config::AgentSettings;
use crate::gateway::GatewayHttpRouter;
use crate::setup::context::AppContext;

/// Gateway as a module.
pub struct AgentModule {
    ctx: Arc<AppContext>,
    redirect_root: bool,
}

impl AgentModule {
    pub fn compose(settings: &AgentSettings, root: &RootContext) -> Self {
        Self::new(AppContext::build(settings, root))
    }

    /// Wraps an already initialized context with root redirect enabled.
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            ctx,
            redirect_root: true,
        }
    }

    /// Omits the `GET /` redirect so the host binary can mount its own root handler.
    pub fn without_root(mut self) -> Self {
        self.redirect_root = false;
        self
    }
}

impl AgentModuleTrait for AgentModule {
    fn name(&self) -> &'static str {
        "gateway"
    }

    fn http(&self) -> Option<(String, Router)> {
        let router = GatewayHttpRouter::new(self.ctx.clone());
        let http = if self.redirect_root {
            router.console_router()
        } else {
            router.admin_router()
        };
        Some((String::new(), http))
    }
}
