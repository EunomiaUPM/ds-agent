//! `DataPlaneRouter`: hooks go to the transfer's data plane; mocked data planes.

use std::str::FromStr;
use std::sync::Arc;

use common::test_utils::scopes::TestUsers;
use dataplane_api::entities::{
    TransferContextConnectorRole, TransferDirection, TransferProfile, TransferRole,
};
use dataplane_api::extensions::{BuiltDataPlane, DataPlaneSpec};
use transfer_agent::protocols::dsp::facades::dataplane_facade::{
    DataPlaneFacadeTrait, DataPlaneRouter, DataplaneHookContext, MockDataPlaneFacadeTrait,
};
use urn::Urn;

fn ctx() -> DataplaneHookContext {
    DataplaneHookContext {
        process_id: Urn::from_str("urn:transfer-process:router-1").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role: TransferRole::Provider,
        transfer_direction: TransferDirection::Pull,
        connector_instance: TransferContextConnectorRole::ConsumerNotHavingConnector,
        data_address: None,
        resolved_data_address: None,
        is_restart: false,
        reason: None,
    }
}

fn plane(id: &str, facade: MockDataPlaneFacadeTrait) -> BuiltDataPlane {
    BuiltDataPlane {
        id: id.to_string(),
        spec: Arc::new(DataPlaneSpec {
            profiles: &[TransferProfile::HTTP_PULL],
            labels: &[],
            enforces_data_access: true,
            build: |_| unreachable!(),
        }),
        facade: Arc::new(facade),
    }
}

/// With one data plane every hook goes to it.
#[tokio::test]
async fn a_single_plane_gets_every_hook() {
    let mut facade = MockDataPlaneFacadeTrait::new();
    facade
        .expect_on_transfer_start_post()
        .times(1)
        .returning(|_| Ok(None));
    let router = DataPlaneRouter::new(vec![plane("only", facade)]);
    assert!(
        router
            .on_transfer_start_post(&ctx())
            .await
            .unwrap()
            .is_none()
    );
}

/// With no data plane, or several and none chosen, a hook fails without calling any.
#[tokio::test]
async fn no_plane_or_no_choice_fails() {
    let empty = DataPlaneRouter::new(vec![]);
    assert!(empty.on_transfer_request_pre(&ctx()).await.is_err());
    let several = DataPlaneRouter::new(vec![
        plane("a", MockDataPlaneFacadeTrait::new()),
        plane("b", MockDataPlaneFacadeTrait::new()),
    ]);
    assert!(several.on_transfer_request_pre(&ctx()).await.is_err());
}
