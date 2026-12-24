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

//! The DSP plane as a module: the DSP, RPC and BFF routes, and the workers that act on their own.

use common_access::Access;
use std::sync::{Arc, Mutex};

use crate::protocols::dsp::grpc::dataflow::DataflowCallbackService;
use crate::protocols::dsp::http::bff::TransferBffRouter;
use crate::protocols::dsp::http::dataflow::DataflowCallbackRouter;
use crate::protocols::dsp::http::dsp::DspRouter;
use crate::protocols::dsp::http::rpc::TransferRpcRouter;
use crate::protocols::dsp::setup::context::DspContext;
use crate::protocols::dsp::workers::{AgreementEndsWorker, DataplaneSignalWorker};
use crate::services::dataflows::DataflowServiceTrait;
use crate::setup::context::AppContext;
use axum::Router;
use common_dsp::paths;
use dataplane::proxy::DataAccessGate;
use dataplane::{DataplaneSignalReceiver, DataplaneSignalSender};
use policy_api::setup::FrozenExtensions;
use tonic::service::RoutesBuilder;
use ymir_core::errors::Outcome;
use ymir_module_loader::AgentModuleTrait;
use ymir_module_loader::BackgroundWorker;

/// What the dataplane hands back to the DSP plane.
pub struct DspLinks {
    /// Where the dataplane tells how a transfer goes.
    pub signals: DataplaneSignalReceiver,
    /// Where the callbacks of remote data planes go; none when every data plane is in the process.
    pub callbacks: Option<DataplaneSignalSender>,
    /// The flows of other control planes, when served.
    pub dataflows: Option<Arc<dyn DataflowServiceTrait>>,
    /// It forgets the agreements that end.
    pub gate: Arc<DataAccessGate>,
}

/// DSP transfer: the inbound flow peers call, the outbound flow users call over RPC and BFF, and
/// the workers: auto-start, agreement ends, dataplane signals, and TCK scenarios in TCK mode.
pub struct DspModule {
    ctx: Arc<DspContext>,
    callbacks: Option<DataplaneSignalSender>,
    workers: Mutex<Vec<Box<dyn BackgroundWorker>>>,
}

impl DspModule {
    pub fn compose(
        app: Arc<AppContext>,
        extensions: &FrozenExtensions,
        links: DspLinks,
    ) -> Outcome<Self> {
        let (ctx, mut workers) = DspContext::build(app.clone(), extensions)?;
        workers.push(Box::new(AgreementEndsWorker::new(
            app.ports.notices.clone(),
            Some(links.gate),
            app.clone(),
            ctx.outbound.clone(),
        )));
        workers.push(Box::new(DataplaneSignalWorker::new(
            links.signals,
            app,
            ctx.outbound.clone(),
            links.dataflows,
        )));
        Ok(Self {
            ctx,
            callbacks: links.callbacks,
            workers: Mutex::new(workers),
        })
    }
}

impl AgentModuleTrait for DspModule {
    fn name(&self) -> &'static str {
        "dsp-transfers"
    }

    /// Peers reach the DSP routes with their grant; users reach the RPC and BFF routes with OAuth.
    fn http(&self) -> Option<(String, Router)> {
        let dsp = DspRouter::new(self.ctx.clone()).router();
        let rpc = TransferRpcRouter::new(self.ctx.clone())
            .router()
            .merge(TransferBffRouter::new(self.ctx.clone()).router())
            .route_layer(Access::management(self.ctx.app.oauth_validator.clone()));
        let mut routes = rpc.merge(dsp);
        if let Some(signals) = self.callbacks.clone() {
            tracing::warn!("data plane callbacks served without caller authentication (D8)");
            routes =
                routes.merge(DataflowCallbackRouter::new(self.ctx.app.clone(), signals).router());
        }
        // The TCK trigger is a test hook without user auth: only served in TCK mode.
        if self.ctx.tck_mode() {
            routes = routes.merge(TransferRpcRouter::new(self.ctx.clone()).tck_router());
        }
        Some((paths::TRANSFERS.to_string(), routes))
    }

    /// The callbacks of gRPC data planes, when one outside the process is configured.
    fn grpc(&self, routes: &mut RoutesBuilder) {
        if let Some(signals) = self.callbacks.clone() {
            routes.add_service(DataflowCallbackService::server(signals));
        }
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        std::mem::take(
            &mut *self
                .workers
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}
