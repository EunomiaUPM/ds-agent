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

//! Our native data plane driven by another control plane over Data Plane Signaling.

pub mod external;
pub mod service;

pub use external::ExternalFlows;
pub use service::DataflowService;

use dataplane_api::entities::DataplaneSignal;
use dataplane_remote::signaling::messages::{
    DataFlowMessage, DataFlowResponse, DataFlowStatus, DataFlowTransition, FlowMove, FlowOpening,
};
use ymir_core::errors::Outcome;

#[mockall::automock]
#[async_trait::async_trait]
pub trait DataflowServiceTrait: Send + Sync {
    /// `prepare` or `start`; `start` also opens the flow when nothing prepared it.
    async fn open(
        &self,
        opening: FlowOpening,
        message: DataFlowMessage,
    ) -> Outcome<DataFlowResponse>;

    /// Moves an open flow; ending one that ended does nothing.
    async fn transition(&self, id: &str, to: FlowMove, body: DataFlowTransition) -> Outcome<()>;

    async fn status(&self, id: &str) -> Outcome<DataFlowStatus>;

    /// Tells a flow's control plane what our data plane signals; false when the signal is of a
    /// transfer of ours.
    async fn notify(&self, signal: &DataplaneSignal) -> Outcome<bool>;
}
