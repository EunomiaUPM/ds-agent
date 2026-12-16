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

//! What the DSP plane uses: the agent context, the runners of both flows built on it, the
//! auto-start worker, and the TCK queue in TCK mode.

use std::sync::Arc;

use common::flow::{FlowRunner, IdempotencyGuard};
use common::tck::{TckMapping, TckQueue, TckWorker};
use policy_api::checkpoint::PolicyStage;
use policy_api::setup::FrozenExtensions;
use ymir_core::errors::Outcome;
use ymir_module_loader::workers::BackgroundWorker;

use crate::protocols::dsp::services::agreement_ends::AgreementEndsWorker;
use crate::protocols::dsp::services::auto_start::guard::AutoStartGuard;
use crate::protocols::dsp::services::auto_start::worker::AutoStartWorker;
use crate::protocols::dsp::services::dataplane_signals::DataplaneSignalWorker;
use crate::protocols::dsp::services::dsp_flow::service::TransferDspFlow;
use crate::protocols::dsp::services::dsp_persistence::service::TransferDspPersistence;
use crate::protocols::dsp::services::rpc_flow::service::TransferRpcFlow;
use crate::protocols::dsp::services::tck::guard::TckGuard;
use crate::protocols::dsp::services::tck::player::TransferTckPlayer;
use crate::protocols::dsp::services::tck::service::TransferTckScript;
use crate::services::policy_store::AgreementPolicyStore;
use crate::setup::context::AppContext;

/// The DSP context and the workers its runners need.
type Built = (Arc<DspContext>, Vec<Box<dyn BackgroundWorker>>);

/// The agent context plus the runners peers and users reach through the DSP routes.
pub struct DspContext {
    pub app: Arc<AppContext>,
    pub persistence: TransferDspPersistence,
    pub inbound: Arc<FlowRunner<TransferDspFlow>>,
    pub outbound: Arc<FlowRunner<TransferRpcFlow>>,
    /// Set when `DSP_TCK_MAPPING` is.
    pub tck: Option<TckQueue<TransferTckScript>>,
}

impl DspContext {
    /// The runners on the frozen checkpoints and their workers: auto-start always, the TCK
    /// guard and player in TCK mode.
    pub fn build(app: Arc<AppContext>, extensions: &FrozenExtensions) -> Outcome<Built> {
        let (queue, jobs) = TckMapping::from_env()
            .map(TckQueue::<TransferTckScript>::open)
            .unzip();
        let guard = queue.clone().map(TckGuard::new);
        let (auto_start, auto_start_jobs) = AutoStartGuard::open();
        let outbound = Self::outbound(&app, extensions, guard.as_ref())?;
        let inbound = Self::inbound(&app, extensions, auto_start, guard.as_ref())?;
        let mut workers: Vec<Box<dyn BackgroundWorker>> = vec![Box::new(AutoStartWorker::new(
            auto_start_jobs,
            outbound.clone(),
        ))];
        workers.push(Box::new(AgreementEndsWorker::new(
            app.ports.notices.clone(),
            app.ports.gate(),
            app.clone(),
            outbound.clone(),
        )));
        if let Some(signal_rx) = app.ports.take_dataplane_signals() {
            workers.push(Box::new(DataplaneSignalWorker::new(
                signal_rx,
                app.clone(),
                outbound.clone(),
            )));
        }
        if let Some(jobs) = jobs {
            let player = Arc::new(TransferTckPlayer::new(
                outbound.clone(),
                TransferDspPersistence::new(app.clone()),
            ));
            workers.push(Box::new(TckWorker::new(
                "transfer-tck-scenarios",
                jobs,
                player,
            )));
        }
        let ctx = Self {
            persistence: TransferDspPersistence::new(app.clone()),
            app,
            inbound,
            outbound,
            tck: queue,
        };
        Ok((Arc::new(ctx), workers))
    }

    pub fn tck_mode(&self) -> bool {
        self.tck.is_some()
    }

    /// Peers' messages: replayed when repeated, decided by the agreement's policy, then seen by
    /// the auto-start and TCK guards.
    fn inbound(
        app: &Arc<AppContext>,
        extensions: &FrozenExtensions,
        auto_start: AutoStartGuard,
        tck: Option<&TckGuard>,
    ) -> Outcome<Arc<FlowRunner<TransferDspFlow>>> {
        let store = AgreementPolicyStore::new(
            app.ports.agreements.clone(),
            extensions.compiler.clone(),
            extensions.compiled.clone(),
        )
        .with_groups(app.ports.policy_groups.clone(), app.ports.remote_agreements);
        let stage = PolicyStage::<TransferDspFlow>::new(
            extensions.pdp.clone(),
            Arc::new(store),
            &extensions.checkpoints,
        )?
        .knowing_credentials(extensions.credentials.clone());
        let mut runner = FlowRunner::from_checkpoints(
            Arc::new(TransferDspFlow::new(app.clone())),
            app.units.clone(),
            &extensions.checkpoints,
        )?
        .policy(Arc::new(stage))
        .guard(Arc::new(IdempotencyGuard::new(app.idempotency.clone())))
        .guard(Arc::new(auto_start));
        if let Some(guard) = tck {
            runner = runner.guard(Arc::new(guard.clone()));
        }
        Ok(Arc::new(runner.build()))
    }

    /// Our own messages, with the peer's answer checked.
    fn outbound(
        app: &Arc<AppContext>,
        extensions: &FrozenExtensions,
        tck: Option<&TckGuard>,
    ) -> Outcome<Arc<FlowRunner<TransferRpcFlow>>> {
        let mut runner = FlowRunner::from_checkpoints(
            Arc::new(TransferRpcFlow::new(app.clone())),
            app.units.clone(),
            &extensions.checkpoints,
        )?;
        if let Some(guard) = tck {
            runner = runner.guard(Arc::new(guard.clone()));
        }
        Ok(Arc::new(runner.build()))
    }
}
