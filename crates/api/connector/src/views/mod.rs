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

//! What crosses agents: an instance, how it authenticates, how data moves and over what protocol.

pub mod auth;
pub mod instance;
pub mod interaction;
pub mod protocol;
pub mod secret;
pub mod template_value;

pub use auth::{
    ApiKeyLocation, AuthenticationConfig, BasicAuthConfig, OAuthGrantType, TokenExpireAction,
};
pub use instance::{ConnectorInstanceDto, ConnectorMetadata};
pub use interaction::{
    InteractionConfig, PullLifecycle, PushLifecycle, TransferLifetime, MAX_INTERACTION_RETRIES,
    MAX_POLICY_CACHE_TTL_SECS,
};
pub use protocol::{
    HttpSpec, KafkaOffsetReset, KafkaSaslMechanism, KafkaSecurityProtocol, KafkaSpec, ProtocolSpec,
    ALLOWED_KAFKA_CLIENT_PROPERTIES,
};
pub use secret::{SecretSource, SecretString};
pub use template_value::{TemplateMapString, TemplateString, TemplateVecString};
