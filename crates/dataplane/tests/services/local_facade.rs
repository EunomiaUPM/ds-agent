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

//! The native data plane's lifecycle hooks, tested against `DataplaneManager` with mocked
//! dataplane repositories and no-op drivers.

use crate::support::settings::transfer_config_fixture;
use common_test_utils::scopes::TestUsers;
use connector_api::entities::resource::KafkaSpec;
use connector_api::{
    AuthenticationConfig, ConnectorInstanceDto, ConnectorMetadata, HttpSpec, InteractionConfig,
    MockConnectorInstanceFacadeTrait, ProtocolSpec, PushLifecycle, TemplateVecString,
};
use dataplane::data::sea_orm::orm::dataplane_transfers;
use dataplane::engine::dataplane_drivers::authentication::no_op::NoOpAuthenticator;
use dataplane::engine::dataplane_drivers::configuration::no_op::NoOpProxyConfigurator;
use dataplane::engine::dataplane_drivers::pubsub::no_op::NoOpPubSubscriber;
use dataplane::engine::dataplane_drivers::DataplaneDriver;
use dataplane::engine::dataplane_manager::dataplane_driver_factory::MockDataplaneDriverFactoryTrait;
use dataplane::entities::dataplane_transfers::{
    DataplaneTransferDto, InteractionMode, TransferState,
};
use dataplane::facade::DataPlaneLocalFacade;
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use dataplane::DataplaneManager;
use dataplane_api::entities::{
    DataAddressDto, TransferContextConnectorRole, TransferDirection, TransferRole,
};
use dataplane_api::hooks::{DataPlaneFacadeTrait, DataplaneHookContext};
use serde_json::json;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use urn::Urn;

fn make_facade_with_state(
    role: dataplane::entities::dataplane_transfers::TransferRole,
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
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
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
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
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
    if matches!(
        role,
        dataplane::entities::dataplane_transfers::TransferRole::Provider
    ) {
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
        dataplane::entities::dataplane_transfers::TransferRole::Provider,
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
        agreement_id: None,
        counter_party_id: None,
        profile: None,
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
        dataplane::entities::dataplane_transfers::TransferRole::Consumer,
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
        agreement_id: None,
        counter_party_id: None,
        profile: None,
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
        dataplane::entities::dataplane_transfers::TransferRole::Provider,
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
        agreement_id: None,
        counter_party_id: None,
        profile: None,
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
    let (facade, history) = make_facade_with_state(
        dataplane::entities::dataplane_transfers::TransferRole::Consumer,
        InteractionMode::Pull,
        TransferState::Init,
    );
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
        agreement_id: None,
        counter_party_id: None,
        profile: None,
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

fn make_init_facade() -> (DataPlaneLocalFacade, Arc<Mutex<Vec<TransferState>>>) {
    let history = Arc::new(Mutex::new(Vec::new()));
    let mut svc = MockDataplaneTransferServiceTrait::new();
    let hist_create = history.clone();
    svc.expect_create().returning(move |_, cmd| {
        hist_create.lock().unwrap().push(cmd.state.clone());
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
                id: cmd.id.as_ref().expect("dataplane id").to_string(),
                transfer_process_id: cmd.transfer_process_id.to_string(),
                role: cmd.role.clone(),
                interaction_mode: cmd.interaction_mode.clone(),
                state: cmd.state.clone(),
                connector_instance_id: cmd.connector_instance_id.as_ref().map(ToString::to_string),
                ingress_config: cmd.ingress_config.clone(),
                egress_config: cmd.egress_config.clone(),
                flow_control: None,
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });
    let hist_edit = history.clone();
    svc.expect_edit().returning(move |_, dp_id, edit| {
        let mut guard = hist_edit.lock().unwrap();
        if let Some(new_st) = &edit.state {
            guard.push(new_st.clone());
        }
        let current = guard.last().cloned().unwrap_or(TransferState::Init);
        Ok(DataplaneTransferDto {
            inner: dataplane_transfers::Model {
                user_id: "tenant-1".to_string(),
                user_role: ymir_core::types::access::RolePath::root(),
                visibility: ymir_core::types::access::Visibility::Private,
                id: dp_id.to_string(),
                transfer_process_id: "urn:transfer-process:hook-init".to_string(),
                role: dataplane::entities::dataplane_transfers::TransferRole::Provider,
                interaction_mode: InteractionMode::Push,
                state: current,
                connector_instance_id: None,
                ingress_config: edit.ingress_config.clone().unwrap_or_else(|| json!("NoOp")),
                egress_config: edit.egress_config.clone().unwrap_or_else(|| json!("NoOp")),
                flow_control: edit.flow_control.clone(),
                created_at: chrono::Utc::now().into(),
                updated_at: None,
            },
            fields: Default::default(),
            logs: vec![],
        })
    });
    let manager = DataplaneManager::new(
        Arc::new(svc),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
    );
    (DataPlaneLocalFacade::new(Arc::new(manager)), history)
}

/// Kafka provider push initializes cleanly when SetInit returns Ok without an HTTP ingress address.
#[tokio::test]
async fn provider_push_on_request_post_accepts_ok_for_kafka_connector() {
    let (facade, history) = make_init_facade();
    let kafka_connector = ConnectorInstanceDto {
        id: Urn::from_str("urn:connector-instance:kafka-1").unwrap(),
        user_id: "tenant-1".to_string(),
        metadata: ConnectorMetadata {
            name: None,
            author: None,
            description: None,
            version: None,
            created_at: None,
        },
        authentication_config: AuthenticationConfig::NoAuth,
        interaction: InteractionConfig::Push(PushLifecycle::new(
            ProtocolSpec::Kafka(KafkaSpec {
                brokers: TemplateVecString::Value(vec!["redpanda:9092".to_string()]),
                topic: "telemetry.events".to_string(),
                ..KafkaSpec::default()
            }),
            None,
        )),
        distribution_id: Urn::from_str("urn:distribution:kafka-1").unwrap(),
    };
    let ctx = DataplaneHookContext {
        process_id: Urn::from_str("urn:transfer-process:hook-kafka").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role: TransferRole::Provider,
        transfer_direction: TransferDirection::Push,
        connector_instance: TransferContextConnectorRole::ProviderHavingConnector(Box::new(
            kafka_connector,
        )),
        data_address: Some(
            DataAddressDto {
                endpoint_type: "https://w3id.org/idsa/v4.1/HTTP".to_string(),
                endpoint: Some("https://consumer.example.org/dataplane/proxy/sink-1".to_string()),
                endpoint_properties: None,
            }
            .into(),
        ),
        resolved_data_address: None,
        is_restart: false,
        agreement_id: None,
        counter_party_id: None,
        profile: None,
        reason: None,
    };

    let out = facade.on_transfer_request_post(&ctx).await.unwrap();
    assert!(out.is_none());
    assert_eq!(
        history.lock().unwrap().last().cloned(),
        Some(TransferState::Ready)
    );
}

/// HTTP provider push initializes cleanly when SetInit produces an internal OkWithAddress ingress.
#[tokio::test]
async fn provider_push_on_request_post_accepts_address_for_http_connector() {
    let (facade, history) = make_init_facade();
    let http_connector = ConnectorInstanceDto {
        id: Urn::from_str("urn:connector-instance:http-push-1").unwrap(),
        user_id: "tenant-1".to_string(),
        metadata: ConnectorMetadata {
            name: None,
            author: None,
            description: None,
            version: None,
            created_at: None,
        },
        authentication_config: AuthenticationConfig::NoAuth,
        interaction: InteractionConfig::Push(PushLifecycle::new(
            ProtocolSpec::Http(HttpSpec {
                url_template: "https://backend.example.org/webhooks".to_string(),
                method: TemplateVecString::Value(vec!["POST".to_string()]),
                headers: None,
                body_template: None,
            }),
            None,
        )),
        distribution_id: Urn::from_str("urn:distribution:http-push-1").unwrap(),
    };
    let ctx = DataplaneHookContext {
        process_id: Urn::from_str("urn:transfer-process:hook-http-push").unwrap(),
        owner: TestUsers::owner("tenant-1"),
        role: TransferRole::Provider,
        transfer_direction: TransferDirection::Push,
        connector_instance: TransferContextConnectorRole::ProviderHavingConnector(Box::new(
            http_connector,
        )),
        data_address: Some(
            DataAddressDto {
                endpoint_type: "https://w3id.org/idsa/v4.1/HTTP".to_string(),
                endpoint: Some("https://consumer.example.org/dataplane/proxy/sink-2".to_string()),
                endpoint_properties: None,
            }
            .into(),
        ),
        resolved_data_address: None,
        is_restart: false,
        agreement_id: None,
        counter_party_id: None,
        profile: None,
        reason: None,
    };

    let out = facade.on_transfer_request_post(&ctx).await.unwrap();
    assert!(out.is_none());
    assert_eq!(
        history.lock().unwrap().last().cloned(),
        Some(TransferState::Ready)
    );
}

/// The native data plane is in `transfer.dataplane` and is built with the manager handed over.
#[test]
fn the_native_plane_registers_and_builds_with_the_manager() {
    use common_extensions::{ExtensionContext, ExtensionsConfig, Freezer};
    use dataplane_api::entities::TransferProfile;
    use dataplane_api::extensions::DataPlanes;

    let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
    let planes = DataPlanes::freeze(&mut freezer);
    let catalogue = freezer.finish().expect("one data plane freezes");
    assert!(catalogue
        .entries
        .iter()
        .any(|e| e.point == DataPlanes::POINT && e.key == "eunomia-native"));
    assert!(
        planes.build(Arc::new(())).is_err(),
        "no manager, no native plane"
    );

    let manager = DataplaneManager::new(
        Arc::new(MockDataplaneTransferServiceTrait::new()),
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
    );
    let built = planes.build(Arc::new(manager)).unwrap();
    assert_eq!(built.len(), 1);
    assert!(built[0].spec.enforces_data_access);
    assert!(built[0].spec.profiles.contains(&TransferProfile::HTTP_PULL));
}
