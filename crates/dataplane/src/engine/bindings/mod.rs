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

//! `dataplane.binding`: how the native data plane talks to the provider's source, one piece per
//! protocol. A new protocol declares a piece here; `DataplaneDriverFactory` does not change.

mod http;
mod kafka;

use std::sync::Arc;

use crate::engine::runtime_parameters::KeystoreLookup;
use common_extensions::linkme::{self, distributed_slice};
use common_extensions::{ExtensionContext, ExtensionsConfig, Freezer, NativeDecl, Table};

use crate::engine::dataplane_drivers::{DriverProxyConfiguratorTrait, DriverPubSubTrait};
use crate::entities::dataplane_transfers::InteractionMode;
use crate::relay::KafkaRelaySupervisor;

/// What a binding may need of the running data plane.
#[derive(Clone)]
pub struct BindingServices {
    pub keystore: Option<Arc<dyn KeystoreLookup>>,
    pub kafka: Arc<KafkaRelaySupervisor>,
}

/// One protocol of the provider's source.
#[mockall::automock]
pub trait BindingTrait: Send + Sync {
    /// Who sets up the proxy of a transfer in `mode`; none when the protocol does not do it.
    fn configurator(&self, mode: &InteractionMode)
        -> Option<Arc<dyn DriverProxyConfiguratorTrait>>;

    /// Who subscribes to the source and unsubscribes from it, in push.
    fn subscriber(&self, services: &BindingServices) -> Arc<dyn DriverPubSubTrait>;
}

pub type BindingDecl = NativeDecl<dyn BindingTrait>;

#[distributed_slice]
#[linkme(crate = linkme)]
pub static BINDINGS: [BindingDecl];

/// The frozen `dataplane.binding` point, by protocol key (`ProtocolSpec::key`).
pub struct Bindings {
    table: Table<dyn BindingTrait>,
}

impl Bindings {
    pub const POINT: &'static str = "dataplane.binding";

    pub fn freeze(freezer: &mut Freezer) -> Self {
        Self {
            table: freezer.table(Self::POINT, BINDINGS.iter()),
        }
    }

    /// The linked bindings on their own, for a data plane composed without a registry.
    pub fn linked() -> Self {
        Self::freeze(&mut Freezer::new(
            ExtensionContext::bare(),
            ExtensionsConfig::default(),
        ))
    }

    /// Bindings given by hand, for tests.
    pub fn of(pieces: Vec<(&str, Arc<dyn BindingTrait>)>) -> Self {
        Self {
            table: Table::of(Self::POINT, pieces),
        }
    }

    pub fn get(&self, protocol: &str) -> Option<&Arc<dyn BindingTrait>> {
        self.table.get(protocol)
    }
}
