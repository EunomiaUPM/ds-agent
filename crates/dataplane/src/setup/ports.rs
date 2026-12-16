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

//! Ports the dataplane consumes: connector instances, owned by the catalog agent.

use std::sync::Arc;

use common::config::services::traits::TransferConfigTrait;
use common::config::services::TransferConfig;
use connector::{ConnectorInstanceFacadeTrait, ConnectorInstanceRemoteFacade};
use keystore::{ParameterStore, SecretStore};
use ymir_module_loader::root_context::RootContext;

use policy_api::services::credentials::CredentialSource;
use policy_api::services::decision::PolicyDecisionPointTrait;

use crate::engine::bindings::Bindings;
use crate::proxy::gate::TransferPolicyPortTrait;
use crate::signals::DataplaneSignalSender;

pub type SharedKeystoreStores = (
    Arc<dyn ParameterStore<serde_json::Value>>,
    Arc<dyn SecretStore>,
);

pub type AccessPorts = (
    Arc<dyn TransferPolicyPortTrait>,
    Arc<dyn PolicyDecisionPointTrait>,
    CredentialSource,
);

/// Ports the dataplane consumes: connector instances, control-plane signals, and optional shared keystore stores.
#[derive(Clone)]
pub struct DataplanePorts {
    pub connector: Arc<dyn ConnectorInstanceFacadeTrait>,
    pub signals: DataplaneSignalSender,
    pub keystore_stores: Option<SharedKeystoreStores>,
    /// The protocols the native data plane speaks.
    pub bindings: Arc<Bindings>,
    /// Policy port, PDP, and optional credential PIP; without them nothing is gated.
    pub access: Option<AccessPorts>,
}

impl DataplanePorts {
    /// Microservices: the catalog's connector API.
    pub fn remote(config: &TransferConfig, _root: &RootContext) -> Self {
        Self {
            connector: Arc::new(ConnectorInstanceRemoteFacade::new(config.catalog())),
            signals: DataplaneSignalSender::noop(),
            keystore_stores: None,
            bindings: Arc::new(Bindings::linked()),
            access: None,
        }
    }

    /// Monolith: the catalog's in-process adapter.
    pub fn local(connector: Arc<dyn ConnectorInstanceFacadeTrait>) -> Self {
        Self {
            connector,
            signals: DataplaneSignalSender::noop(),
            keystore_stores: None,
            bindings: Arc::new(Bindings::linked()),
            access: None,
        }
    }

    /// Uses the bindings the boot froze.
    pub fn with_bindings(mut self, bindings: Arc<Bindings>) -> Self {
        self.bindings = bindings;
        self
    }

    /// Attaches a control-plane signal sender (`Completed` / `Failed`).
    pub fn with_signals(mut self, signals: DataplaneSignalSender) -> Self {
        self.signals = signals;
        self
    }

    /// Gates data access with a policy port, a decision point, and an optional credential PIP.
    pub fn with_access(
        mut self,
        policies: Arc<dyn TransferPolicyPortTrait>,
        pdp: Arc<dyn PolicyDecisionPointTrait>,
        credentials: CredentialSource,
    ) -> Self {
        self.access = Some((policies, pdp, credentials));
        self
    }

    /// Reuses already constructed keystore stores instead of instantiating duplicate repositories.
    pub fn with_keystore_stores(mut self, stores: SharedKeystoreStores) -> Self {
        self.keystore_stores = Some(stores);
        self
    }
}
