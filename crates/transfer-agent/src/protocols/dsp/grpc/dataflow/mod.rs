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

//! Where a gRPC data plane tells us how a flow goes: `DataFlowCallbacks` becomes a
//! `DataplaneSignal` for the signal worker. Callers are not authenticated yet (D8, teammate's).

use std::str::FromStr;

use dataplane::DataplaneSignalSender;
use dataplane_remote::grpc::proto::data_flow_callbacks_server::{
    DataFlowCallbacks, DataFlowCallbacksServer,
};
use dataplane_remote::grpc::proto::{FlowAck, FlowTransition};
use dataplane_remote::signaling::messages::{DataFlowTransition, FlowNotice};
use tonic::{Request, Response, Status};
use urn::Urn;

pub struct DataflowCallbackService {
    signals: DataplaneSignalSender,
}

impl DataflowCallbackService {
    pub fn server(signals: DataplaneSignalSender) -> DataFlowCallbacksServer<Self> {
        DataFlowCallbacksServer::new(Self { signals })
    }

    fn notify(
        &self,
        notice: FlowNotice,
        request: Request<FlowTransition>,
    ) -> Result<Response<FlowAck>, Status> {
        let transition = request.into_inner();
        let id = Urn::from_str(&transition.data_flow_id)
            .map_err(|_| Status::invalid_argument("data_flow_id is not a transfer process"))?;
        let body = DataFlowTransition {
            message_id: None,
            data_address: transition.data_address.map(Into::into),
            reason: transition.reason,
        };
        self.signals.emit(notice.signal(id, body));
        Ok(Response::new(FlowAck {}))
    }
}

#[tonic::async_trait]
impl DataFlowCallbacks for DataflowCallbackService {
    async fn prepared(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        self.notify(FlowNotice::Prepared, r)
    }

    async fn started(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        self.notify(FlowNotice::Started, r)
    }

    async fn completed(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        self.notify(FlowNotice::Completed, r)
    }

    async fn errored(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        self.notify(FlowNotice::Errored, r)
    }
}
