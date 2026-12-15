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

//! What every remote data plane shares: the translation of the hooks, the messages, and the
//! transport each modality provides.

mod dataplane;
mod decl;
pub mod messages;

pub use dataplane::SignalingDataPlane;
pub use decl::RemoteDataPlaneDecl;

use ymir_core::errors::Outcome;

use crate::signaling::messages::{
    DataFlowMessage, DataFlowResponse, DataFlowTransition, FlowMove, FlowOpening,
};

/// How the calls of the signaling protocol reach one data plane.
#[mockall::automock]
#[async_trait::async_trait]
pub trait SignalingTransport: Send + Sync {
    /// `prepare` or `start`.
    async fn open(
        &self,
        opening: FlowOpening,
        message: DataFlowMessage,
    ) -> Outcome<DataFlowResponse>;

    /// A transition of the open flow `flow_id`.
    async fn transition(
        &self,
        flow_id: &str,
        to: FlowMove,
        body: DataFlowTransition,
    ) -> Outcome<()>;
}
