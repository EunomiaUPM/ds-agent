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

//! Our data plane driven by another control plane: mocked hooks and control plane, over one
//! dataplane process kept in memory.

use std::str::FromStr;
use std::sync::{Arc, Mutex};

use common_access::facades::agreement::MockAgreementFacadeTrait;
use common_access::facades::catalog::{CatalogDistribution, MockCatalogFacadeTrait};
use connector_api::{ConnectorInstanceDto, MockConnectorInstanceFacadeTrait};
use dataplane::entities::dataplane_transfers::{
    DataplaneTransferDto, EditDataplaneTransferDto, TransferState,
};
use dataplane::proxy::TransferPolicyPortTrait;
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use dataplane_api::entities::DataplaneSignal;
use dataplane_api::entities::{DataAddressDto, TransferContextConnectorRole, TransferRole};
use dataplane_api::hooks::MockDataPlaneFacadeTrait;
use dataplane_remote::dps::MockControlPlaneTrait;
use dataplane_remote::signaling::messages::{
    DataFlowMessage, DataFlowTransition, FlowMove, FlowNotice, FlowOpening,
};
use policy_store::InMemoryPolicyGroupStore;
use serde_json::{Value, json};
use transfer_agent::TransferConflict;
use transfer_agent::data::repo::transfer_process::MockTransferProcessRepoTrait;
use transfer_agent::entities::dataflow::ExternalFlow;
use transfer_agent::services::data_access::DataAccessAgreements;
use transfer_agent::services::dataflows::{DataflowService, DataflowServiceTrait, ExternalFlows};
use transfer_agent::services::policy_store::AgreementPolicyStore;
use urn::Urn;
use ymir_core::errors::Errors;

use crate::support::context::TestContext;
use crate::support::extensions::TestExtensions;

const AGREEMENT: &str = "urn:agreement:theirs";
const DATASET: &str = "urn:dataset:1";

type Process = Arc<Mutex<Option<DataplaneTransferDto>>>;

fn process(state: &str) -> DataplaneTransferDto {
    serde_json::from_value(json!({
        "id": "urn:dataplane-transfer:1", "userId": "system", "userRole": "/admin",
        "visibility": "Private", "transferProcessId": "urn:dataflow:flow-1",
        "role": "Provider", "interactionMode": "Pull", "state": state,
        "connectorInstanceId": null, "ingressConfig": {}, "egressConfig": {},
        "flowControl": null, "createdAt": "2026-12-15T10:00:00Z", "updatedAt": null,
        "fields": {}, "logs": []
    }))
    .unwrap()
}

/// A flow `service` opened before, in `state`.
fn opened(state: &str) -> Process {
    let mut stored = process(state);
    stored.fields = [
        ("callbackAddress", "http://cp"),
        ("controlPlaneProcessId", "tp-1"),
        ("profile", "http-pull"),
        ("agreementId", AGREEMENT),
    ]
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .into();
    Arc::new(Mutex::new(Some(stored)))
}

fn transfers(stored: &Process) -> MockDataplaneTransferServiceTrait {
    let mut service = MockDataplaneTransferServiceTrait::new();
    let read = stored.clone();
    service.expect_get_by_process_id().returning(move |_, id| {
        read.lock()
            .unwrap()
            .clone()
            .ok_or_else(|| Errors::missing_resource(id.to_string(), "no process"))
    });
    let written = stored.clone();
    service
        .expect_edit()
        .returning(move |_, _, edit: &EditDataplaneTransferDto| {
            let mut slot = written.lock().unwrap();
            let current = slot.as_mut().unwrap();
            current.fields = edit.fields.clone().unwrap();
            Ok(current.clone())
        });
    service
}

fn agreement(id: &str) -> Value {
    json!({
        "@context": "http://www.w3.org/ns/odrl.jsonld", "@type": "Agreement", "@id": id,
        "target": DATASET, "assigner": "did:web:us", "assignee": "did:web:them",
        "timestamp": "2026-12-01T00:00:00Z", "permission": [{"action": "use"}]
    })
}

/// A control plane that answers `id` as the agreement of `tp-1`.
fn control_plane(id: &'static str) -> MockControlPlaneTrait {
    let mut control_plane = MockControlPlaneTrait::new();
    control_plane
        .expect_agreement()
        .withf(|callback, process| callback == "http://cp" && process == "tp-1")
        .returning(move |_, _| Ok(agreement(id)));
    control_plane
}

fn flows(stored: &Process, control_plane: MockControlPlaneTrait) -> Arc<ExternalFlows> {
    let compiler = TestExtensions::frozen().compiler;
    let flows = ExternalFlows::new(Arc::new(control_plane), compiler);
    flows.bind(Arc::new(transfers(stored)));
    Arc::new(flows)
}

fn service(
    stored: &Process,
    native: MockDataPlaneFacadeTrait,
    control_plane: MockControlPlaneTrait,
) -> DataflowService {
    let mut catalog = MockCatalogFacadeTrait::new();
    catalog.expect_get_distributions().returning(|_| {
        Ok(["kafka+push", "http+pull"]
            .map(|format| CatalogDistribution {
                id: format!("urn:distribution:{}", &format[..4]),
                dataset_id: DATASET.into(),
                dct_format: Some(format.into()),
                dcat_access_service: "urn:service:1".into(),
            })
            .into())
    });
    let mut connectors = MockConnectorInstanceFacadeTrait::new();
    connectors
        .expect_get_instance_by_distribution()
        .withf(|id| id.to_string() == "urn:distribution:http")
        .returning(|_| Ok(Some(connector())));
    let ctx = TestContext::new()
        .catalog(catalog)
        .connectors(connectors)
        .build();
    DataflowService::new(ctx, Arc::new(native), flows(stored, control_plane))
}

fn connector() -> ConnectorInstanceDto {
    serde_json::from_value(json!({
        "id": "urn:connector-instance:1",
        "authenticationConfig": {"type": "NO_AUTH"},
        "interaction": {
            "mode": "PULL", "lifetime": "INFINITE",
            "dataAccess": {"protocol": "HTTP", "urlTemplate": "http://backend", "method": ["GET"]}
        },
        "distributionId": "urn:distribution:http"
    }))
    .unwrap()
}

fn message(role: Option<TransferRole>) -> DataFlowMessage {
    DataFlowMessage {
        message_id: "m1".into(),
        data_flow_id: "flow-1".into(),
        process_id: "tp-1".into(),
        agreement_id: Some(AGREEMENT.into()),
        counter_party_id: Some("did:web:them".into()),
        profile: Some("https://w3id.org/dspace-sig/profile/http-pull".into()),
        callback_address: Some("http://cp".into()),
        role,
        data_address: None,
        labels: vec![],
    }
}

fn address() -> DataAddressDto {
    DataAddressDto {
        endpoint_type: "HTTP".into(),
        endpoint: Some("http://us/data".into()),
        endpoint_properties: None,
    }
}

fn urn() -> Urn {
    ExternalFlow::urn("flow-1").unwrap()
}

/// `start` alone opens the provider's flow on the connector of the agreement's dataset in that
/// profile, starts it and answers where to read.
#[tokio::test]
async fn start_serves_the_dataset_of_the_agreement() {
    let stored = Process::default();
    let mut native = MockDataPlaneFacadeTrait::new();
    let created = stored.clone();
    native
        .expect_on_transfer_request_post()
        .withf(|ctx| {
            matches!(&ctx.connector_instance,
                TransferContextConnectorRole::ProviderHavingConnector(c)
                    if c.id.to_string() == "urn:connector-instance:1")
        })
        .times(1)
        .returning(move |_| {
            *created.lock().unwrap() = Some(process("Ready"));
            Ok(None)
        });
    native
        .expect_on_transfer_start_pre()
        .times(1)
        .returning(|_| Ok(Some(address())));
    native
        .expect_on_transfer_start_post()
        .withf(|ctx| ctx.resolved_data_address.is_some())
        .times(1)
        .returning(|_| Ok(None));

    let service = service(&stored, native, control_plane(AGREEMENT));
    let answer = service
        .open(FlowOpening::Start, message(None))
        .await
        .unwrap();
    assert_eq!(answer.data_address, Some(address()));
    assert_eq!(answer.state.as_deref(), Some("STARTED"));
    let flow = ExternalFlow::of(stored.lock().unwrap().as_ref().unwrap()).unwrap();
    assert_eq!(
        (flow.callback, flow.process_id),
        ("http://cp".into(), "tp-1".into())
    );
}

/// A consumer's `prepare` needs no connector, so the agreement is not asked for.
#[tokio::test]
async fn prepare_opens_the_consumer_side() {
    let stored = Process::default();
    let mut native = MockDataPlaneFacadeTrait::new();
    let created = stored.clone();
    native
        .expect_on_transfer_request_pre()
        .times(1)
        .returning(move |_| {
            *created.lock().unwrap() = Some(process("Ready"));
            Ok(None)
        });
    let service = service(&stored, native, MockControlPlaneTrait::new());
    let answer = service
        .open(FlowOpening::Prepare, message(None))
        .await
        .unwrap();
    assert_eq!(answer.state.as_deref(), Some("PREPARED"));
}

/// An agreement that is not the one of the flow opens nothing.
#[tokio::test]
async fn another_agreement_opens_nothing() {
    let service = service(
        &Process::default(),
        MockDataPlaneFacadeTrait::new(),
        control_plane("urn:agreement:other"),
    );
    let refused = service.open(FlowOpening::Start, message(None)).await;
    assert!(refused.is_err());
}

/// Without a callback, or in a profile nobody serves, the message is refused.
#[tokio::test]
async fn incomplete_messages_are_refused() {
    let service = service(
        &Process::default(),
        MockDataPlaneFacadeTrait::new(),
        MockControlPlaneTrait::new(),
    );
    let mut no_callback = message(None);
    no_callback.callback_address = None;
    let mut unserved = message(None);
    unserved.profile = Some("sftp-pull".into());
    for refused in [no_callback, unserved] {
        let answer = service.open(FlowOpening::Start, refused).await;
        assert!(
            matches!(answer, Err(Errors::FormatError { .. })),
            "{answer:?}"
        );
    }
}

/// A transfer of our own is not a flow: it cannot be opened, moved, nor is its signal taken.
#[tokio::test]
async fn our_own_transfers_are_out_of_reach() {
    let stored: Process = Arc::new(Mutex::new(Some(process("Started"))));
    let service = service(
        &stored,
        MockDataPlaneFacadeTrait::new(),
        MockControlPlaneTrait::new(),
    );
    let opened = service.open(FlowOpening::Start, message(None)).await;
    assert!(opened.is_err_and(|e| e.downcast::<TransferConflict>().is_some()));
    let moved = service
        .transition("flow-1", FlowMove::Terminate, DataFlowTransition::default())
        .await;
    assert!(matches!(moved, Err(Errors::MissingResourceError { .. })));
    let signal = DataplaneSignal::Completed {
        transfer_process_id: urn(),
    };
    assert!(!service.notify(&signal).await.unwrap());
}

/// A flow that completes by itself is taken down and its control plane told; completing it
/// again does nothing.
#[tokio::test]
async fn completion_is_told_to_the_control_plane() {
    let stored = opened("Started");
    let mut native = MockDataPlaneFacadeTrait::new();
    native
        .expect_on_transfer_completion_pre()
        .times(1)
        .returning(|_| Ok(None));
    let ended = stored.clone();
    native
        .expect_on_transfer_completion_post()
        .times(1)
        .returning(move |_| {
            ended.lock().unwrap().as_mut().unwrap().inner.state = TransferState::Terminated;
            Ok(None)
        });
    let mut control_plane = MockControlPlaneTrait::new();
    control_plane
        .expect_notify()
        .withf(|callback, process, notice, _| {
            callback == "http://cp" && process == "tp-1" && *notice == FlowNotice::Completed
        })
        .times(1)
        .returning(|_, _, _, _| Ok(()));

    let service = service(&stored, native, control_plane);
    let signal = DataplaneSignal::Completed {
        transfer_process_id: urn(),
    };
    assert!(service.notify(&signal).await.unwrap());
    assert_eq!(service.status("flow-1").await.unwrap().state, "COMPLETED");
    service
        .transition("flow-1", FlowMove::Completed, DataFlowTransition::default())
        .await
        .unwrap();
}

/// The gate gets the agreement of a flow from its control plane; one it cannot check denies.
#[tokio::test]
async fn the_gate_asks_the_control_plane() {
    for (answered, admitted) in [(AGREEMENT, true), ("urn:agreement:other", false)] {
        let mut processes = MockTransferProcessRepoTrait::new();
        processes
            .expect_get_transfer_process_by_id()
            .returning(|_, _| Ok(None));
        let agreements = Arc::new(MockAgreementFacadeTrait::new());
        let frozen = TestExtensions::frozen();
        let store = AgreementPolicyStore::new(
            agreements.clone(),
            Arc::new(InMemoryPolicyGroupStore::new()),
            false,
            frozen.compiler,
            frozen.compiled,
        );
        let gated = DataAccessAgreements::new(
            Arc::new(processes),
            agreements,
            Arc::new(store),
            Some(flows(&opened("Started"), control_plane(answered))),
        )
        .resolve_group(&Urn::from_str("urn:dataflow:flow-1").unwrap())
        .await;
        assert_eq!(gated.is_ok(), admitted);
        if let Ok(gated) = gated {
            assert_eq!(gated.group.assignee.as_deref(), Some("did:web:them"));
            assert_eq!(gated.group.policies.len(), 1);
        }
    }
}
