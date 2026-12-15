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

//! Hears `dp:agreement:changed`: on a final state the gate drops the agreement, its uses are
//! consolidated, and every transfer we provide under it is terminated over DSP.

use std::sync::Arc;
use std::time::Duration;

use common::facades::agreement::{AgreementChange, AgreementNoticesTrait};
use dataplane::DataplaneSignal;
use dataplane::proxy::DataAccessGate;
use futures_util::StreamExt;
use tokio_util::sync::CancellationToken;
use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_data::paginated_spec::{Page, Sort};
use ymir_module_loader::workers::BackgroundWorker;
use ymir_oauth::OwnerScope;

use crate::entities::filters::TransferProcessFilter;
use crate::entities::protocol::{ProtocolState, TransferRole};
use crate::protocols::dsp::entities::state::TransferDSPState;
use crate::protocols::dsp::services::dataplane_signals::DataplaneSignalWorker;
use crate::protocols::dsp::services::rpc_flow::service::TransferRpcFlow;
use crate::setup::context::AppContext;
use common::flow::FlowRunner;

pub struct AgreementEndsWorker {
    notices: Arc<dyn AgreementNoticesTrait>,
    gate: Option<Arc<DataAccessGate>>,
    app: Arc<AppContext>,
    runner: Arc<FlowRunner<TransferRpcFlow>>,
}

impl AgreementEndsWorker {
    pub const CODE: &'static str = "AGREEMENT_ENDED";
    /// Transfers cut per state and notice; more than this is not expected of one agreement.
    const BATCH: u32 = 500;
    const RESUBSCRIBE: Duration = Duration::from_secs(5);

    pub fn new(
        notices: Arc<dyn AgreementNoticesTrait>,
        gate: Option<Arc<DataAccessGate>>,
        app: Arc<AppContext>,
        runner: Arc<FlowRunner<TransferRpcFlow>>,
    ) -> Self {
        Self {
            notices,
            gate,
            app,
            runner,
        }
    }

    /// Acts on one change; only a final state does anything.
    pub async fn on_change(&self, change: &AgreementChange) {
        if !change.state.is_final() {
            return;
        }
        if let Some(gate) = &self.gate {
            gate.forget_agreement(&change.agreement_id);
            gate.usage().consolidate_one(&change.agreement_id).await;
        }
        let Ok(agreement_id) = change.agreement_id.parse::<Urn>() else {
            return;
        };
        for state in [
            TransferDSPState::REQUESTED,
            TransferDSPState::STARTED,
            TransferDSPState::SUSPENDED,
        ] {
            for process in self.provided(&agreement_id, state).await {
                let signal = DataplaneSignal::Failed {
                    transfer_process_id: process,
                    code: Self::CODE.into(),
                    reason: format!("agreement {}", change.state),
                };
                DataplaneSignalWorker::process_signal(
                    self.app.clone(),
                    self.runner.clone(),
                    signal,
                    &DataplaneSignalWorker::DEFAULT_RETRY_DELAYS_MS,
                )
                .await;
            }
        }
    }

    /// Our provider transfers under the agreement in `state`.
    async fn provided(&self, agreement_id: &Urn, state: TransferDSPState) -> Vec<Urn> {
        let filter = TransferProcessFilter {
            agreement_id: Some(agreement_id.clone()),
            role: Some(TransferRole::Provider),
            state: Some(ProtocolState(state.to_string().into())),
            ..Default::default()
        };
        let found = self
            .app
            .repos
            .transfer_process_repo()
            .get_all_transfer_processes(
                &OwnerScope::All,
                &filter,
                &Page::new(Self::BATCH, None),
                &Sort::CreatedAtAsc,
            )
            .await;
        match found {
            Ok(processes) => processes.iter().map(|p| p.id().as_urn().clone()).collect(),
            Err(e) => {
                tracing::warn!(agreement = %agreement_id, error = %e, "transfers not listed");
                Vec::new()
            }
        }
    }
}

#[async_trait::async_trait]
impl BackgroundWorker for AgreementEndsWorker {
    fn name(&self) -> &'static str {
        "transfer-agreement-ends"
    }

    async fn run(self: Box<Self>, token: CancellationToken) -> Outcome<()> {
        loop {
            let mut changes = match self.notices.subscribe().await {
                Ok(changes) => changes,
                Err(e) => {
                    tracing::warn!(error = %e, "agreement notices unavailable");
                    tokio::select! {
                        _ = token.cancelled() => return Ok(()),
                        _ = tokio::time::sleep(Self::RESUBSCRIBE) => continue,
                    }
                }
            };
            loop {
                tokio::select! {
                    _ = token.cancelled() => return Ok(()),
                    change = changes.next() => match change {
                        Some(change) => self.on_change(&change).await,
                        None => break,
                    },
                }
            }
        }
    }
}
