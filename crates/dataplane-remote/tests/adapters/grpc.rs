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

//! The gRPC adapter against an in-process fake data plane that records each call it gets.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use common::extensions::{DataPlaneConfig, DataPlaneModality, ExtensionContext, Modality};
use dataplane_api::entities::TransferRole;
use dataplane_api::hooks::DataPlaneFacadeTrait;
use dataplane_remote::configured::ConfiguredDataPlanes;
use dataplane_remote::grpc::proto::data_plane_server::{DataPlane, DataPlaneServer};
use dataplane_remote::grpc::proto::{
    DataAddress, DataFlow, DataFlowReply, DescribeReply, DescribeRequest, FlowAck, FlowTransition,
};
use tonic::{Request, Response, Status};
use ymir_core::errors::Outcome;

use crate::support::ctx;

type Calls = Arc<Mutex<Vec<String>>>;

/// Serves one profile and answers `Start` with an address.
struct S3Files {
    profile: &'static str,
    calls: Calls,
}

impl S3Files {
    fn opened(&self, verb: &str, flow: Request<DataFlow>) -> Response<DataFlowReply> {
        let flow = flow.into_inner();
        self.calls
            .lock()
            .unwrap()
            .push(format!("{verb} {}", flow.profile.unwrap_or_default()));
        Response::new(DataFlowReply {
            data_address: Some(DataAddress {
                endpoint_type: "HTTP".into(),
                endpoint: Some(format!("http://data/{verb}")),
                endpoint_properties: vec![],
            }),
            state: "STARTED".into(),
        })
    }

    fn moved(&self, verb: &str, flow: Request<FlowTransition>) -> Response<FlowAck> {
        let id = flow.into_inner().data_flow_id;
        self.calls.lock().unwrap().push(format!("{verb} {id}"));
        Response::new(FlowAck {})
    }
}

#[tonic::async_trait]
impl DataPlane for S3Files {
    async fn describe(
        &self,
        _: Request<DescribeRequest>,
    ) -> Result<Response<DescribeReply>, Status> {
        Ok(Response::new(DescribeReply {
            version: "0.3.0".into(),
            profiles: vec![self.profile.into()],
            labels: vec!["s3".into()],
        }))
    }

    async fn prepare(&self, r: Request<DataFlow>) -> Result<Response<DataFlowReply>, Status> {
        Ok(self.opened("prepare", r))
    }

    async fn start(&self, r: Request<DataFlow>) -> Result<Response<DataFlowReply>, Status> {
        Ok(self.opened("start", r))
    }

    async fn started(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        Ok(self.moved("started", r))
    }

    async fn suspend(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        Ok(self.moved("suspend", r))
    }

    async fn resume(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        Ok(self.moved("resume", r))
    }

    async fn complete(&self, r: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        Ok(self.moved("complete", r))
    }

    async fn terminate(&self, _: Request<FlowTransition>) -> Result<Response<FlowAck>, Status> {
        Err(Status::failed_precondition("already gone"))
    }
}

async fn serve(profile: &'static str) -> (String, Calls) {
    let calls: Calls = Arc::default();
    let addr: SocketAddr = {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        probe.local_addr().unwrap()
    };
    let service = S3Files {
        profile,
        calls: calls.clone(),
    };
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(DataPlaneServer::new(service))
            .serve(addr),
    );
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    (format!("http://{addr}"), calls)
}

fn config(endpoint: String) -> DataPlaneConfig {
    DataPlaneConfig {
        id: "s3-files".into(),
        modality: DataPlaneModality::Grpc,
        endpoint,
        profiles: vec![],
        labels: vec![],
        enforces_data_access: false,
        callback: None,
    }
}

async fn plane(endpoint: String) -> Outcome<Arc<dyn DataPlaneFacadeTrait>> {
    let decls = ConfiguredDataPlanes::declare(&[config(endpoint)]).await?;
    let cx = ExtensionContext::bare();
    let spec = decls[0].build(&cx)?;
    (spec.build)(&cx)
}

/// What it says in `Describe` is what the catalogue shows, whatever the configuration says.
#[tokio::test]
async fn describe_declares_the_plane() {
    let (url, _) = serve("http-pull").await;
    let decls = ConfiguredDataPlanes::declare(&[config(url)]).await.unwrap();
    let meta = decls[0].meta();
    assert_eq!(meta.key, "s3-files");
    assert_eq!(meta.modality, Modality::Grpc);
    assert_eq!(meta.crate_version, "0.3.0");
    assert_eq!(meta.details["profiles"][0], "http-pull");
    assert_eq!(meta.details["labels"][0], "s3");
}

/// One that does not answer, or serves a profile we do not know, stops the boot.
#[tokio::test]
async fn a_silent_or_unknown_plane_stops_the_boot() {
    let silent = plane("http://127.0.0.1:9".into()).await.err();
    assert!(format!("{silent:?}").contains("EXT_GRPC_DESCRIBE"));
    let (url, _) = serve("carrier-pigeon").await;
    let unknown = plane(url).await.err();
    assert!(format!("{unknown:?}").contains("carrier-pigeon"));
}

/// The hooks reach the service, and its address comes back.
#[tokio::test]
async fn hooks_reach_the_service() {
    let (url, calls) = serve("http-pull").await;
    let plane = plane(url).await.unwrap();
    let provider = ctx(TransferRole::Provider, false);
    let address = plane.on_transfer_start_pre(&provider).await.unwrap();
    assert_eq!(
        address.unwrap().endpoint.as_deref(),
        Some("http://data/start")
    );
    plane.on_transfer_suspension_pre(&provider).await.unwrap();
    plane
        .on_transfer_start_pre(&ctx(TransferRole::Provider, true))
        .await
        .unwrap();
    let id = provider.process_id.to_string();
    assert_eq!(
        *calls.lock().unwrap(),
        [
            "start https://w3id.org/dspace-sig/profile/http-pull".to_string(),
            format!("suspend {id}"),
            format!("resume {id}"),
        ]
    );
}

/// A refused call fails the hook with what the service said.
#[tokio::test]
async fn a_refused_call_fails_the_hook() {
    let (url, _) = serve("http-pull").await;
    let plane = plane(url).await.unwrap();
    let refused = plane
        .on_transfer_termination_pre(&ctx(TransferRole::Provider, false))
        .await;
    assert!(format!("{:?}", refused.err()).contains("already gone"));
}
