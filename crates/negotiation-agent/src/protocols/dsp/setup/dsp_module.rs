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

//! The door of the peers: the DSP negotiation routes, the RPC and BFF ones users negotiate with,
//! and the TCK trigger in TCK mode.

use std::sync::Arc;

use axum::Router;
use common_access::Access;
use common_dsp::paths;
use common_workers::WorkersOnce;
use policy_core::FrozenExtensions;
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentModuleTrait, BackgroundWorker};

use crate::protocols::dsp::http::bff::NegotiationBffRouter;
use crate::protocols::dsp::http::dsp::DspRouter;
use crate::protocols::dsp::http::rpc::NegotiationRpcRouter;
use crate::protocols::dsp::setup::context::DspContext;
use crate::setup::context::AppContext;

/// DSP negotiation: the inbound flow peers call, the outbound flow users call, and the TCK
/// scenario worker when `DSP_TCK_MAPPING` is set.
pub struct DspModule {
    ctx: Arc<DspContext>,
    workers: WorkersOnce,
}

impl DspModule {
    pub fn compose(app: Arc<AppContext>, extensions: &FrozenExtensions) -> Outcome<Self> {
        let (ctx, workers) = DspContext::build(app, extensions)?;
        Ok(Self {
            ctx,
            workers: WorkersOnce::new(workers),
        })
    }
}

impl AgentModuleTrait for DspModule {
    fn name(&self) -> &'static str {
        "dsp-negotiations"
    }

    /// Peers reach the DSP routes with their grant; users reach the RPC and BFF routes with OAuth.
    fn http(&self) -> Option<(String, Router)> {
        let dsp = DspRouter::new(self.ctx.clone()).router();
        let users = NegotiationRpcRouter::new(self.ctx.clone())
            .router()
            .merge(NegotiationBffRouter::new(self.ctx.clone()).router())
            .route_layer(Access::management(self.ctx.app.oauth_validator.clone()));
        let mut routes = users.merge(dsp);
        // The TCK trigger is a test hook without user auth: only served in TCK mode.
        if self.ctx.tck_mode() {
            routes = routes.merge(NegotiationRpcRouter::new(self.ctx.clone()).tck_router());
        }
        Some((paths::NEGOTIATIONS.to_string(), routes))
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        self.workers.take()
    }
}
