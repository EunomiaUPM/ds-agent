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

//! In-process dataplane facade lifecycle hooks, tested against `DataplaneManager` with mocked
//! dataplane repositories and no-op drivers.

use common::test_utils::config_fixtures::transfer_config_fixture;
use common::test_utils::scopes::TestUsers;
use connector::MockConnectorInstanceFacadeTrait;
use dataplane::data::sea_orm::orm::dataplane_transfers;
use dataplane::engine::dataplane_drivers::authentication::no_op::NoOpAuthenticator;
use dataplane::engine::dataplane_drivers::configuration::no_op::NoOpProxyConfigurator;
use dataplane::engine::dataplane_drivers::pubsub::no_op::NoOpPubSubscriber;
use dataplane::engine::dataplane_drivers::DataplaneDriver;
use dataplane::engine::dataplane_manager::dataplane_driver_factory::MockDataplaneDriverFactoryTrait;
use dataplane::entities::dataplane_transfers::{
    DataplaneTransferDto, InteractionMode, TransferRole as DpRole, TransferState,
};
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use dataplane::DataplaneManager;
use serde_json::json;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use transfer_agent::entities::protocol::{TransferDirection, TransferRole};
use transfer_agent::protocols::dsp::entities::context_common::TransferContextConnectorRole;
use transfer_agent::protocols::dsp::entities::data_address::DataAddressDto;
use transfer_agent::protocols::dsp::facades::dataplane_facade::local::DataPlaneLocalFacade;
use transfer_agent::protocols::dsp::facades::dataplane_facade::{
    DataPlaneFacadeTrait, DataplaneHookContext,
};
use urn::Urn;

fn make_facade_with_state(
    role: DpRole,
    mode: InteractionMode,
    initial: TransferState,
) -> (DataPlaneLocalFacade, Arc<Mutex<Vec<TransferState>>>) {
    let history = Arc::new(Mutex::new(vec![initial]));
    let mut svc = MockDataplaneTransferServiceTrait::new();
    let hist_get = history.clone();
    let role_clone = role.clone();
    let mode_clone = mode.clone();
    svc.expect_get_by_process_id().returning(move |_, tp_urn| {
        let current = hist_get.lock().unwrap().last().cloned().unwrap();
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::oauth::RolePath::root(),
                visibility: ymir_core::types::participants::Visibility::Private,
                id: "urn:dataplane-transfer:hook-test-1".to_string(),
                transfer_process_id: tp_urn.to_string(),
                role: role_clone.clone(),
                interaction_mode: mode_clone.clone(),
                state: current,
                connector_instance_id: None,
                ingress_config: json!("NoOp"),
                egress_config: json!("NoOp"),
                flow_control: None,
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });
    let hist_edit = history.clone();
    let role_edit = role.clone();
    let mode_edit = mode.clone();
    svc.expect_edit().returning(move |_, tp_urn, edit| {
        let mut guard = hist_edit.lock().unwrap();
        if let Some(new_st) = &edit.state {
            guard.push(new_st.clone());
        }
        let current = guard.last().cloned().unwrap();
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::oauth::RolePath::root(),
                visibility: ymir_core::types::participants::Visibility::Private,
                id: "urn:dataplane-transfer:hook-test-1".to_string(),
                transfer_process_id: tp_urn.to_string(),
                role: role_edit.clone(),
                interaction_mode: mode_edit.clone(),
                state: current,
                connector_instance_id: None,
                ingress_config: json!("NoOp"),
                egress_config: json!("NoOp"),
                flow_control: None,
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });

    let mut manager = DataplaneManager::new(
        Arc::new(svc),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
    );
    if matches!(role, DpRole::Provider) {
        let mut mock_factory = MockDataplaneDriverFactoryTrait::new();
        let mode_for_driver = mode.clone();
        mock_factory
            .expect_get_or_create_driver()
            .returning(move |_| {
                Ok(DataplaneDriver {
                    authenticator: Arc::new(NoOpAuthenticator),
                    proxy_configurator: Arc::new(NoOpProxyConfigurator),
                    subscriber: match mode_for_driver {
                        InteractionMode::Pull => None,
                        InteractionMode::Push => Some(Arc::new(NoOpPubSubscriber)),
                    },
                })
            });
        manager = manager.with_driver_factory(Arc::new(mock_factory));
    }
    (DataPlaneLocalFacade::new(Arc::new(manager)), history)
}

/// Completion and termination stop an active provider pull transfer before marking it terminated.
#[tokio::test]
async fn completion_and_termination_drive_provider_pull_to_terminated() {
    let (facade, history) = make_facade_with_state(
        DpRole::Provider,
        InteractionMode::Pull,
        TransferState::Started,
    );
    let ctx = DataplaneHookContext {
        process_id: Urn::from_str("urn:transfer-process:hook-1").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role: TransferRole::Provider,
        transfer_direction: TransferDirection::Pull,
        connector_instance: TransferContextConnectorRole::ConsumerNotHavingConnector,
        data_address: None,
        resolved_data_address: None,
        is_restart: false,
        reason: None,
    };

    facade.on_transfer_completion_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Started,
            TransferState::Stopped,
            TransferState::Terminated
        ]
    );

    *history.lock().unwrap() = vec![TransferState::Started];
    facade.on_transfer_termination_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Started,
            TransferState::Stopped,
            TransferState::Terminated
        ]
    );
}

/// Consumer push transitions through subscribing, unsubscribing, and terminating across lifecycle hooks.
#[tokio::test]
async fn consumer_push_lifecycle_uses_subscribing_unsubscribing_and_terminating() {
    let (facade, history) = make_facade_with_state(
        DpRole::Consumer,
        InteractionMode::Push,
        TransferState::Ready,
    );
    let mut ctx = DataplaneHookContext {
        process_id: Urn::from_str("urn:transfer-process:hook-2").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role: TransferRole::Consumer,
        transfer_direction: TransferDirection::Push,
        connector_instance: TransferContextConnectorRole::ConsumerNotHavingConnector,
        data_address: None,
        resolved_data_address: None,
        is_restart: false,
        reason: None,
    };

    facade.on_transfer_start_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Ready,
            TransferState::Subscribing,
            TransferState::Started
        ]
    );

    facade.on_transfer_suspension_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Ready,
            TransferState::Subscribing,
            TransferState::Started,
            TransferState::Unsubscribing,
            TransferState::Stopped
        ]
    );

    ctx.is_restart = true;
    facade.on_transfer_start_post(&ctx).await.unwrap();
    assert_eq!(
        history.lock().unwrap().last().cloned(),
        Some(TransferState::Started)
    );

    ctx.is_restart = false;
    *history.lock().unwrap() = vec![TransferState::Started];
    facade.on_transfer_termination_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Started,
            TransferState::Unsubscribing,
            TransferState::Stopped,
            TransferState::Terminated
        ]
    );
}

/// Provider push follows the same subscribing and unsubscribing state transitions as consumer push.
#[tokio::test]
async fn provider_push_lifecycle_symmetric_with_consumer_push() {
    let (facade, history) = make_facade_with_state(
        DpRole::Provider,
        InteractionMode::Push,
        TransferState::Ready,
    );
    let ctx = DataplaneHookContext {
        process_id: Urn::from_str("urn:transfer-process:hook-3").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role: TransferRole::Provider,
        transfer_direction: TransferDirection::Push,
        connector_instance: TransferContextConnectorRole::ConsumerNotHavingConnector,
        data_address: None,
        resolved_data_address: None,
        is_restart: false,
        reason: None,
    };

    facade.on_transfer_start_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Ready,
            TransferState::Subscribing,
            TransferState::Started
        ]
    );

    facade.on_transfer_completion_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Ready,
            TransferState::Subscribing,
            TransferState::Started,
            TransferState::Unsubscribing,
            TransferState::Stopped,
            TransferState::Terminated
        ]
    );
}

/// Consumer pull configures on initial start and resumes from stopped without reconfiguring.
#[tokio::test]
async fn consumer_pull_lifecycle_configures_on_first_start_and_restarts_from_stopped() {
    let (facade, history) =
        make_facade_with_state(DpRole::Consumer, InteractionMode::Pull, TransferState::Init);
    let mut ctx = DataplaneHookContext {
        process_id: Urn::from_str("urn:transfer-process:hook-4").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role: TransferRole::Consumer,
        transfer_direction: TransferDirection::Pull,
        connector_instance: TransferContextConnectorRole::ConsumerNotHavingConnector,
        data_address: Some(
            DataAddressDto {
                endpoint_type: "https://w3id.org/idsa/v4.1/HTTP".to_string(),
                endpoint: Some("http://provider.example/dataplane/proxy/p1".to_string()),
                endpoint_properties: None,
            }
            .into(),
        ),
        resolved_data_address: None,
        is_restart: false,
        reason: None,
    };

    facade.on_transfer_start_post(&ctx).await.unwrap();
    assert_eq!(
        *history.lock().unwrap(),
        vec![
            TransferState::Init,
            TransferState::Configuring,
            TransferState::Auth,
            TransferState::Ready,
            TransferState::Started
        ]
    );

    facade.on_transfer_suspension_post(&ctx).await.unwrap();
    assert_eq!(
        history.lock().unwrap().last().cloned(),
        Some(TransferState::Stopped)
    );

    ctx.is_restart = true;
    facade.on_transfer_start_post(&ctx).await.unwrap();
    assert_eq!(
        history.lock().unwrap().last().cloned(),
        Some(TransferState::Started)
    );

    ctx.is_restart = false;
    facade.on_transfer_completion_post(&ctx).await.unwrap();
    assert_eq!(
        history.lock().unwrap().last().cloned(),
        Some(TransferState::Terminated)
    );
}
