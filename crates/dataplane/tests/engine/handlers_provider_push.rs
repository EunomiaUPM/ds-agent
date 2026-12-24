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

//! DataplaneHandlerProviderPush: each state step with a mocked transfer service.

use dataplane::engine::dataplane_manager::dataplane_commands::{
    DataplaneCommandStateMachine, DataplaneInitCommandTypes,
};
use dataplane::engine::dataplane_manager::dataplane_context::DataplaneContext;
use dataplane::engine::dataplane_manager::dataplane_driver_factory::DataplaneDriverFactory;
use std::sync::Arc;

use crate::support::settings::transfer_config_fixture;
use connector_api::{
    AuthenticationConfig, ConnectorInstanceDto, ConnectorMetadata, HttpSpec, InteractionConfig,
    ProtocolSpec, PushLifecycle, TemplateVecString,
};
use dataplane::data::sea_orm::orm::dataplane_transfers;
use dataplane::engine::dataplane_drivers::authentication::no_op::NoOpAuthenticator;
use dataplane::engine::dataplane_drivers::configuration::no_op::NoOpProxyConfigurator;
use dataplane::engine::dataplane_drivers::pubsub::no_op::NoOpPubSubscriber;
use dataplane::engine::dataplane_drivers::DataplaneDriver;
use dataplane::engine::dataplane_manager::dataplane_commands::DataplaneInitCommandDirection;
use dataplane::engine::dataplane_manager::dataplane_handlers_provider_push::DataplaneHandlerProviderPush;
use dataplane::entities::dataplane_transfers::{
    DataplaneRole, DataplaneTransferDto, InteractionMode, TransferState,
};
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use dataplane::DataplaneAddress;
use std::str::FromStr;
use urn::Urn;

use connector_api::MockConnectorInstanceFacadeTrait;

const DP_URN: &str = "urn:dataplane-transfer:1";
const TP_URN: &str = "urn:transfer-process:1";
const CONNECTOR_URN: &str = "urn:connector-instance:1";

// A provider-push connector: NoAuth + HTTP subscribe endpoint.
fn connector_fixture() -> ConnectorInstanceDto {
    ConnectorInstanceDto {
        id: Urn::from_str(CONNECTOR_URN).unwrap(),
        user_id: "user-1".to_string(),
        metadata: ConnectorMetadata {
            name: None,
            author: None,
            description: None,
            version: None,
            created_at: None,
        },
        authentication_config: AuthenticationConfig::NoAuth,
        interaction: InteractionConfig::Push(PushLifecycle {
            lifetime: Default::default(),
            max_retries: None,
            policy_cache_ttl_secs: None,
            subscribe: ProtocolSpec::Http(HttpSpec {
                url_template: "http://consumer-webhook.example.com/events".to_string(),
                method: TemplateVecString::Value(vec!["POST".to_string()]),
                headers: None,
                body_template: None,
            }),
            unsubscribe: Some(ProtocolSpec::Http(HttpSpec {
                url_template: "http://consumer-webhook.example.com/events".to_string(),
                method: TemplateVecString::Value(vec!["DELETE".to_string()]),
                headers: None,
                body_template: None,
            })),
        }),
        distribution_id: Urn::from_str("urn:distribution:1").unwrap(),
    }
}

// The address where this provider sends pushed events (the consumer's webhook).
fn push_address_fixture() -> DataplaneAddress {
    DataplaneAddress {
        endpoint_type: "HTTP".to_string(),
        endpoint: "http://consumer-webhook.example.com/events".to_string(),
        authorization_type: Some("Bearer".to_string()),
        authorization: Some("webhook-token".to_string()),
    }
}

fn dto(state: TransferState) -> DataplaneTransferDto {
    DataplaneTransferDto {
        inner: dataplane_transfers::Model {
            user_id: "tenant-1".to_string(),
            user_role: ymir_core::types::access::RolePath::root(),
            visibility: ymir_core::types::access::Visibility::Private,
            id: DP_URN.to_string(),
            transfer_process_id: TP_URN.to_string(),
            role: DataplaneRole::Provider,
            interaction_mode: InteractionMode::Push,
            state,
            connector_instance_id: Some(CONNECTOR_URN.to_string()),
            ingress_config: serde_json::json!("NoOp"),
            egress_config: serde_json::json!("NoOp"),
            flow_control: None,
            created_at: chrono::Utc::now().into(),
            updated_at: None,
        },
        fields: Default::default(),
        logs: vec![],
    }
}

fn handler(
    entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait>,
) -> DataplaneHandlerProviderPush {
    DataplaneHandlerProviderPush::new(
        entity,
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
        None,
        Arc::new(DataplaneDriverFactory::new()),
    )
}

async fn init_context(
    entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait>,
) -> DataplaneContext {
    DataplaneContext::from_init(
        entity,
        Arc::new(MockConnectorInstanceFacadeTrait::new()),
        transfer_config_fixture(),
        DataplaneInitCommandTypes::AsProvider {
            owner: common_test_utils::scopes::TestUsers::owner("tenant-1"),
            transfer_process_id: Urn::from_str(TP_URN).unwrap(),
            connector_instance: connector_fixture(),
            direction: DataplaneInitCommandDirection::Push {
                data_address: Some(push_address_fixture()),
            },
        },
    )
    .await
    .unwrap()
}

fn driver_with_subscriber() -> DataplaneDriver {
    DataplaneDriver {
        authenticator: Arc::new(NoOpAuthenticator),
        proxy_configurator: Arc::new(NoOpProxyConfigurator),
        subscriber: Some(Arc::new(NoOpPubSubscriber)),
    }
}

fn expect_create(mock: &mut MockDataplaneTransferServiceTrait) {
    mock.expect_create()
        .times(1)
        .returning(|_, _| Ok(dto(TransferState::Init)));
}

fn expect_put(mock: &mut MockDataplaneTransferServiceTrait, expected: TransferState) {
    let check = expected.clone();
    mock.expect_edit()
        .times(1)
        .withf(move |_, _, edit| edit.state == Some(check.clone()))
        .returning(move |_, _, _| Ok(dto(expected.clone())));
}

/// set_configuring is atomic: configure proxy (NoOp) - put(Configuring).
/// Does NOT proceed to auth or ready.
#[tokio::test]
async fn set_configuring_persists_configuring_state_and_preserves_connector() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Configuring);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_configuring(context).await;

    assert!(result.is_ok());
    let ctx = result.unwrap();
    assert_eq!(
        ctx.dataplane_process().inner.state,
        TransferState::Configuring
    );
    assert!(ctx.driver().is_some());
    let conn = ctx
        .connector_instance()
        .expect("connector must be preserved");
    assert_eq!(conn.id, Urn::from_str(CONNECTOR_URN).unwrap());
    let addr = ctx
        .forward_dataplane_address()
        .expect("push address must be preserved");
    assert_eq!(addr.endpoint, "http://consumer-webhook.example.com/events");
}

/// set_auth is atomic: NoAuth connector config - put(Auth). Does NOT proceed to ready.
#[tokio::test]
async fn set_auth_persists_auth_state() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Auth);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_auth(context).await;

    assert!(result.is_ok());
    let ctx = result.unwrap();
    assert_eq!(ctx.dataplane_process().inner.state, TransferState::Auth);
    assert!(ctx.connector_instance().is_some());
}

/// set_ready persists Ready exactly once.
#[tokio::test]
async fn set_ready_persists_state() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Ready);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_ready(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Ready
    );
}

/// set_started persists Started exactly once.
#[tokio::test]
async fn set_started_persists_state() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Started);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_started(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Started
    );
}

/// set_stopped persists Stopped exactly once.
#[tokio::test]
async fn set_stopped_persists_state() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Stopped);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_stopped(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Stopped
    );
}

/// set_terminating persists Terminated exactly once.
#[tokio::test]
async fn set_terminating_persists_state() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Terminated);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_terminating(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Terminated
    );
}

/// With a driver carrying a subscriber: put(Subscribing) - subscribe - set_started -
/// put(Started).
#[tokio::test]
async fn set_subscribing_with_driver_activates_push() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Subscribing);
    expect_put(&mut mock, TransferState::Started);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let mut context = init_context(entity.clone()).await;
    context.set_driver(driver_with_subscriber());

    let result = handler(entity).set_subscribing(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Started
    );
}

/// Without a driver (init context default): set_subscribing is a no-op.
#[tokio::test]
async fn set_subscribing_without_driver_is_noop() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_subscribing(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Init
    );
}

/// With a driver carrying a subscriber: put(Unsubscribing) - unsubscribe - set_stopped -
/// put(Stopped).
#[tokio::test]
async fn set_unsubscribing_with_driver_deactivates_push() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);
    expect_put(&mut mock, TransferState::Unsubscribing);
    expect_put(&mut mock, TransferState::Stopped);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let mut context = init_context(entity.clone()).await;
    context.set_driver(driver_with_subscriber());

    let result = handler(entity).set_unsubscribing(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Stopped
    );
}

/// Without a driver: set_unsubscribing is a no-op.
#[tokio::test]
async fn set_unsubscribing_without_driver_is_noop() {
    let mut mock = MockDataplaneTransferServiceTrait::new();
    expect_create(&mut mock);

    let entity: Arc<dyn dataplane::services::dataplane_transfers::DataplaneTransferServiceTrait> =
        Arc::new(mock);
    let context = init_context(entity.clone()).await;

    let result = handler(entity).set_unsubscribing(context).await;

    assert!(result.is_ok());
    assert_eq!(
        result.unwrap().dataplane_process().inner.state,
        TransferState::Init
    );
}
