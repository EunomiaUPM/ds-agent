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

//! The contract of the connector: what a template and an instance are, how their parameters are
//! resolved, and how other agents reach the instances.
//!
//! The dataplane and transfer depend only on this crate; the tables, services and routes are in
//! `connector`, which the catalog agent hosts.
//!
//! Modules: [`entities`], [`facades`].

pub mod entities;
pub mod facades;

pub use entities::auth_config::{
    ApiKeyLocation, AuthenticationConfig, BasicAuthConfig, OAuthGrantType, TokenExpireAction,
};
pub use entities::common::secret_management::{SecretSource, SecretString};
pub use entities::connector_instance::{ConnectorInstanceDto, ConnectorInstantiationDto};
pub use entities::connector_template::{ConnectorMetadata, ConnectorTemplateDto};
pub use entities::interaction::{
    InteractionConfig, PullLifecycle, PushLifecycle, TransferLifetime, MAX_INTERACTION_RETRIES,
    MAX_POLICY_CACHE_TTL_SECS,
};
pub use entities::parameters::keystore_lookup::KeystoreLookup;
pub use entities::parameters::runtime_parameters_resolver::RuntimeParametersResolver;
pub use entities::parameters::TemplateVecString;
pub use entities::parameters::{template_runtime_parameter_regex, template_runtime_secret_regex};
pub use entities::policy_decision::{PolicyDecisionOutcome, PolicyDecisionPayload};
pub use entities::resource::{
    HttpSpec, KafkaOffsetReset, KafkaSaslMechanism, KafkaSecurityProtocol, KafkaSpec, ProtocolSpec,
    ALLOWED_KAFKA_CLIENT_PROPERTIES,
};
pub use facades::remote::{ActiveTransferRemoteGuard, ConnectorInstanceRemoteFacade};
pub use facades::transfer_guard::{
    ActiveTransferGuard, ActiveTransfers, LateBoundTransferGuard, MockActiveTransferGuard,
};
pub use facades::{ConnectorInstanceFacadeTrait, MockConnectorInstanceFacadeTrait};
