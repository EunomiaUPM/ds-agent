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

//! HTTP sources: proxied in pull, and a webhook subscription in push.

use std::sync::Arc;

use common::extensions::linkme::{self, distributed_slice};
use serde_json::json;

use crate::engine::bindings::{BindingDecl, BindingServices, BindingTrait, BINDINGS};
use crate::engine::dataplane_drivers::configuration::http_provider_pull::HttpProviderPullConfigurator;
use crate::engine::dataplane_drivers::configuration::http_provider_push::HttpProviderPushConfigurator;
use crate::engine::dataplane_drivers::pubsub::http::HttpPubSubscriber;
use crate::engine::dataplane_drivers::{DriverProxyConfiguratorTrait, DriverPubSubTrait};
use crate::entities::dataplane_transfers::InteractionMode;

pub struct HttpBinding;

#[distributed_slice(BINDINGS)]
#[linkme(crate = linkme)]
static HTTP: BindingDecl = BindingDecl {
    key: "http",
    crate_name: env!("CARGO_PKG_NAME"),
    crate_version: env!("CARGO_PKG_VERSION"),
    replaces: false,
    description: "HTTP endpoint of the provider",
    details: || json!({ "modes": ["PULL", "PUSH"] }),
    build: |_| Ok(Arc::new(HttpBinding)),
};

impl BindingTrait for HttpBinding {
    fn configurator(
        &self,
        mode: &InteractionMode,
    ) -> Option<Arc<dyn DriverProxyConfiguratorTrait>> {
        match mode {
            InteractionMode::Pull => Some(Arc::new(HttpProviderPullConfigurator)),
            InteractionMode::Push => Some(Arc::new(HttpProviderPushConfigurator)),
        }
    }

    fn subscriber(&self, services: &BindingServices) -> Arc<dyn DriverPubSubTrait> {
        Arc::new(HttpPubSubscriber::new(services.keystore.clone()))
    }
}
