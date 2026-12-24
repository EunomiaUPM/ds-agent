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

//! The door of who moves the data: the proxy, on the path each data address announces.

use std::sync::Arc;

use axum::Router;
use ymir_module_loader::AgentModuleTrait;

use crate::engine::dataplane_manager::dataplane_proxy::HTTP_LISTENER_PATH;
use crate::proxy::HttpDataProxy;
use crate::setup::context::AppContext;

pub struct ProxyModule {
    ctx: Arc<AppContext>,
}

impl ProxyModule {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }
}

impl AgentModuleTrait for ProxyModule {
    fn name(&self) -> &'static str {
        "dataplane-proxy"
    }

    /// Without user auth: the token of each transfer and the gate decide.
    fn http(&self) -> Option<(String, Router)> {
        let ctx = &self.ctx;
        let proxy = ctx.config.proxy();
        let router = HttpDataProxy::new(ctx.transfers.clone(), ctx.repo.clone())
            .with_keystore(ctx.keystore_lookup.clone())
            .with_oauth_refresher(ctx.oauth_refresher.clone())
            .with_accept_invalid_certs(proxy.accept_invalid_certs)
            .with_allow_private_egress(proxy.allow_private_egress)
            .with_signals(ctx.ports.signals.clone())
            .with_tracker(ctx.tracker.clone())
            .with_events(ctx.events.clone())
            .with_audit_sender(ctx.audit.clone())
            .with_gate(Some(ctx.gate.clone()))
            .router();
        Some((HTTP_LISTENER_PATH.trim_end_matches('/').to_string(), router))
    }
}
