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

//! The `dataplane.binding` point and the driver factory over it, with a mocked binding.

use std::str::FromStr;
use std::sync::Arc;

use common::extensions::{ExtensionContext, ExtensionsConfig, Freezer};
use dataplane::engine::bindings::{BindingTrait, Bindings, MockBindingTrait};
use dataplane::engine::dataplane_drivers::configuration::no_op::NoOpProxyConfigurator;
use dataplane::engine::dataplane_manager::dataplane_driver_factory::{
    DataplaneDriverFactory, DataplaneDriverFactoryTrait,
};
use dataplane::{DataplaneInitCommandDirection, DataplaneInitCommandTypes};
use urn::Urn;

use crate::handlers_strategy::{connector_fixture, dummy_context};

async fn provider_pull() -> dataplane::engine::dataplane_manager::dataplane_context::DataplaneContext
{
    dummy_context(DataplaneInitCommandTypes::AsProvider {
        owner: common::test_utils::scopes::TestUsers::owner("tenant-1"),
        transfer_process_id: Urn::from_str("urn:tp:1").unwrap(),
        connector_instance: connector_fixture(),
        direction: DataplaneInitCommandDirection::Pull { data_address: None },
    })
    .await
}

/// The native protocols are core entries of the catalogue, each with the modes it does.
#[test]
fn native_bindings_are_in_the_catalogue() {
    let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
    let bindings = Bindings::freeze(&mut freezer);
    let catalogue = freezer.finish().unwrap();
    let keys: Vec<&str> = catalogue
        .entries
        .iter()
        .filter(|e| e.point == Bindings::POINT)
        .map(|e| e.key.as_str())
        .collect();
    assert_eq!(keys, ["http", "kafka"]);
    assert!(bindings.get("http").is_some());
    assert!(bindings.get("sftp").is_none());
}

/// The factory takes the configurator from the binding of the connector's protocol.
#[tokio::test]
async fn the_factory_asks_the_binding() {
    let mut binding = MockBindingTrait::new();
    binding
        .expect_configurator()
        .times(1)
        .returning(|_| Some(Arc::new(NoOpProxyConfigurator)));
    let binding: Arc<dyn BindingTrait> = Arc::new(binding);
    let factory = DataplaneDriverFactory::new()
        .with_bindings(Arc::new(Bindings::of(vec![("http", binding)])));
    let driver = factory
        .get_or_create_driver(&provider_pull().await)
        .unwrap();
    assert!(format!("{:?}", driver.proxy_configurator).contains("NoOp"));
}

/// A protocol without a binding is an error that names it.
#[tokio::test]
async fn an_unbound_protocol_is_refused() {
    let factory = DataplaneDriverFactory::new().with_bindings(Arc::new(Bindings::of(vec![])));
    let refused = factory.get_or_create_driver(&provider_pull().await);
    assert!(format!("{:?}", refused.err()).contains("http"));
}
