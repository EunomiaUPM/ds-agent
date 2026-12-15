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

//! The gRPC client of one data plane.

use std::fmt::Display;
use std::time::Duration;

use common::extensions::{DataPlaneConfig, Modality};
use tonic::transport::{Channel, Endpoint};
use ymir_core::errors::{Errors, Outcome};

use crate::grpc::proto::data_plane_client::DataPlaneClient;
use crate::grpc::proto::{DataAddress, DataFlow, DescribeRequest, FlowTransition};
use crate::signaling::messages::{
    DataFlowMessage, DataFlowResponse, DataFlowTransition, FlowMove, FlowOpening,
};
use crate::signaling::{RemoteDataPlaneDecl, SignalingTransport};

/// A gRPC data plane; it carries no credentials until service identity exists (D8, teammate's).
pub struct GrpcTransport {
    id: String,
    client: DataPlaneClient<Channel>,
}

impl GrpcTransport {
    /// How long it has to answer `Describe` before the pod refuses to start.
    const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(2);
    const CALL_TIMEOUT: Duration = Duration::from_secs(10);

    /// Asks a configured data plane what it serves; its answer takes the place of the profiles
    /// and labels of the configuration.
    pub async fn describe(config: &DataPlaneConfig) -> Outcome<RemoteDataPlaneDecl> {
        let failed = |e: &dyn Display| {
            Errors::crazy(format!(
                "EXT_GRPC_DESCRIBE: dataplanes[{}] did not answer Describe: {e}",
                config.id
            ))
        };
        let channel = Endpoint::from_shared(config.endpoint.clone())
            .map_err(|e| failed(&e))?
            .connect_timeout(Self::DESCRIBE_TIMEOUT)
            .timeout(Self::CALL_TIMEOUT)
            .connect_lazy();
        let mut client = DataPlaneClient::new(channel);
        let reply =
            tokio::time::timeout(Self::DESCRIBE_TIMEOUT, client.describe(DescribeRequest {}))
                .await
                .map_err(|e| failed(&e))?
                .map_err(|e| failed(&e))?
                .into_inner();
        Ok(RemoteDataPlaneDecl {
            config: DataPlaneConfig {
                profiles: reply.profiles,
                labels: reply.labels,
                ..config.clone()
            },
            // Built once per boot; the catalogue keeps origins as static strings.
            origin: Box::leak(config.id.clone().into_boxed_str()),
            version: Box::leak(reply.version.into_boxed_str()),
            modality: Modality::Grpc,
            transport: std::sync::Arc::new(Self {
                id: config.id.clone(),
                client,
            }),
        })
    }

    fn failed(&self, call: &dyn Display, status: &tonic::Status) -> Errors {
        Errors::crazy(format!(
            "dataplane {} refused {call}: {}",
            self.id,
            status.message()
        ))
    }
}

#[async_trait::async_trait]
impl SignalingTransport for GrpcTransport {
    async fn open(
        &self,
        opening: FlowOpening,
        message: DataFlowMessage,
    ) -> Outcome<DataFlowResponse> {
        let mut client = self.client.clone();
        let flow = DataFlow::from(message);
        let reply = match opening {
            FlowOpening::Prepare => client.prepare(flow).await,
            FlowOpening::Start => client.start(flow).await,
        };
        reply
            .map(|r| r.into_inner().into())
            .map_err(|status| self.failed(&opening, &status))
    }

    async fn transition(
        &self,
        flow_id: &str,
        to: FlowMove,
        body: DataFlowTransition,
    ) -> Outcome<()> {
        let mut client = self.client.clone();
        let transition = FlowTransition {
            data_flow_id: flow_id.to_string(),
            data_address: body.data_address.map(DataAddress::from),
            reason: body.reason,
        };
        let reply = match to {
            FlowMove::Started => client.started(transition).await,
            FlowMove::Suspend => client.suspend(transition).await,
            FlowMove::Resume => client.resume(transition).await,
            FlowMove::Completed => client.complete(transition).await,
            FlowMove::Terminate => client.terminate(transition).await,
        };
        reply
            .map(|_| ())
            .map_err(|status| self.failed(&to, &status))
    }
}
