//! `DataPlaneRouter`: hooks go to the transfer's data plane; mocked data planes.

use std::str::FromStr;
use std::sync::Arc;

use common::test_utils::scopes::TestUsers;
use dataplane_api::entities::{
    TransferContextConnectorRole, TransferDirection, TransferProfile, TransferRole,
};
use dataplane_api::extensions::{BuiltDataPlane, DataPlaneSpec};
use dataplane_api::hooks::DataPlaneFacadeTrait;
use dataplane_api::hooks::DataplaneHookContext;
use dataplane_api::hooks::MockDataPlaneFacadeTrait;
use transfer_agent::protocols::dsp::facades::dataplane_facade::DataPlaneRouter;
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
        agreement_id: None,
        counter_party_id: None,
        profile: None,
        reason: None,
    }
}

fn plane(id: &str, facade: MockDataPlaneFacadeTrait) -> BuiltDataPlane {
    plane_for(id, TransferProfile::HTTP_PULL, facade)
}

fn plane_for(
    id: &str,
    profile: TransferProfile,
    facade: MockDataPlaneFacadeTrait,
) -> BuiltDataPlane {
    BuiltDataPlane {
        id: id.to_string(),
        spec: Arc::new(DataPlaneSpec {
            profiles: vec![profile],
            labels: Vec::new(),
            enforces_data_access: true,
            build: Arc::new(|_| unreachable!()),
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

/// With no data plane, or several and no profile, a hook fails without calling any.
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

/// With several data planes the transfer's profile picks the one that serves it.
#[tokio::test]
async fn the_profile_picks_the_plane() {
    let mut push = MockDataPlaneFacadeTrait::new();
    push.expect_on_transfer_request_post()
        .times(1)
        .returning(|_| Ok(None));
    let router = DataPlaneRouter::new(vec![
        plane_for(
            "pull",
            TransferProfile::HTTP_PULL,
            MockDataPlaneFacadeTrait::new(),
        ),
        plane_for("push", TransferProfile::HTTP_PUSH, push),
    ]);
    let mut asking = ctx();
    asking.profile = Some(TransferProfile::HTTP_PUSH);
    router.on_transfer_request_post(&asking).await.unwrap();
    asking.profile = Some(TransferProfile::KAFKA_PUSH);
    assert!(router.on_transfer_request_post(&asking).await.is_err());
}

/// DSP formats map to transfer profiles; an unknown one maps to none.
#[test]
fn formats_map_to_profiles() {
    let cases = [
        ("HttpData-PULL", Some(TransferProfile::HTTP_PULL)),
        ("http+pull", Some(TransferProfile::HTTP_PULL)),
        ("example:HTTP_PULL", Some(TransferProfile::HTTP_PULL)),
        ("HttpData-PUSH", Some(TransferProfile::HTTP_PUSH)),
        ("http+push+finite", Some(TransferProfile::HTTP_PUSH)),
        ("KafkaData-PUSH", Some(TransferProfile::KAFKA_PUSH)),
        ("KafkaData-PULL", None),
        ("S3-PULL", None),
        ("http", None),
    ];
    for (format, profile) in cases {
        assert_eq!(TransferProfile::of_format(format), profile, "{format}");
    }
}
