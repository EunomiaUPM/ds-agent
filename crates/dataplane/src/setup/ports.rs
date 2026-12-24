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

//! What the dataplane needs from the agent that hosts it.

use std::sync::Arc;

use connector_api::ConnectorInstanceFacadeTrait;
use policy_spi::services::credentials::CredentialSource;
use policy_spi::services::decision::PolicyDecisionPointTrait;
use ymir_keystore::KeystoreStores;

use crate::engine::bindings::Bindings;
use crate::proxy::gate::TransferPolicyPortTrait;
use crate::signals::DataplaneSignalSender;

/// Every field is given: a dataplane without `access` would serve data without deciding on it.
#[derive(Clone)]
pub struct DataplanePorts {
    /// The connector instances, owned by the catalog agent.
    pub connector: Arc<dyn ConnectorInstanceFacadeTrait>,
    /// Where the control plane hears that a transfer completed or failed.
    pub signals: DataplaneSignalSender,
    /// The protocols the native data plane speaks.
    pub bindings: Arc<Bindings>,
    pub access: DataAccessPorts,
    /// The parameters and secrets connectors read.
    pub keystore: KeystoreStores,
}

/// What the gate decides each data access with.
#[derive(Clone)]
pub struct DataAccessPorts {
    /// The policies a transfer runs under.
    pub policies: Arc<dyn TransferPolicyPortTrait>,
    pub pdp: Arc<dyn PolicyDecisionPointTrait>,
    /// What the peer holds.
    pub credentials: CredentialSource,
}
