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

//! The gRPC callbacks of a data plane, straight on the service, with a real signal channel.

use dataplane::DataplaneSignalSender;
use dataplane_remote::grpc::proto::data_flow_callbacks_client::DataFlowCallbacksClient;
use dataplane_remote::grpc::proto::{DataAddress, FlowTransition};
use dataplane_spi::entities::DataplaneSignal;
use transfer_agent::protocols::dsp::grpc::dataflow::DataflowCallbackService;

const PID: &str = "urn:uuid:00000000-0000-4000-8000-000000000001";

fn transition(id: &str) -> FlowTransition {
    FlowTransition {
        data_flow_id: id.into(),
        data_address: Some(DataAddress {
            endpoint_type: "HTTP".into(),
            endpoint: Some("http://data".into()),
            endpoint_properties: vec![],
        }),
        reason: Some("disk full".into()),
    }
}

/// Each notice becomes its signal, with the address or the reason it carries.
#[tokio::test]
async fn notices_become_signals() {
    let (tx, mut rx) = DataplaneSignalSender::open(4);
    let mut client = DataFlowCallbacksClient::new(DataflowCallbackService::server(tx));

    client.started(transition(PID)).await.unwrap();
    assert!(matches!(
        rx.try_recv(),
        Ok(DataplaneSignal::Started { address: Some(a), .. })
            if a.endpoint.as_deref() == Some("http://data")
    ));
    client.errored(transition(PID)).await.unwrap();
    assert!(matches!(
        rx.try_recv(),
        Ok(DataplaneSignal::Failed { reason, .. }) if reason == "disk full"
    ));
}

/// A flow id that is not a URN is refused and sends nothing.
#[tokio::test]
async fn a_bad_flow_id_is_refused() {
    let (tx, mut rx) = DataplaneSignalSender::open(4);
    let mut client = DataFlowCallbacksClient::new(DataflowCallbackService::server(tx));
    let status = client.completed(transition("flow 1")).await.unwrap_err();
    assert_eq!(status.code(), tonic::Code::InvalidArgument);
    assert!(rx.try_recv().is_err());
}
