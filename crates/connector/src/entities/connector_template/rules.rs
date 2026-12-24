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

//! What a template must respect beyond the shape of its types, checked before it is stored.

use connector_api::{
    AuthenticationConfig, InteractionConfig, KafkaSaslMechanism, KafkaSecurityProtocol, KafkaSpec,
    ProtocolSpec, TemplateMapString, ALLOWED_KAFKA_CLIENT_PROPERTIES, MAX_POLICY_CACHE_TTL_SECS,
};
use ymir_core::errors::{Errors, Outcome};

/// Maximum `maxRetries` accepted on an interaction lifecycle so misconfigurations cannot stall
/// transfers indefinitely.
pub const MAX_INTERACTION_RETRIES: u32 = 20;

pub trait InteractionRules {
    /// The limits of retries and cache, and that Kafka is only used to subscribe.
    fn validate(&self) -> Outcome<()>;
}

impl InteractionRules for InteractionConfig {
    fn validate(&self) -> Outcome<()> {
        if let Some(retries) = self.max_retries() {
            if retries > MAX_INTERACTION_RETRIES {
                return Err(Errors::validation(
                    format!(
                        "interaction maxRetries ({retries}) exceeds maximum allowed ({MAX_INTERACTION_RETRIES})"
                    ),
                ));
            }
        }
        if let Some(ttl) = self.policy_cache_ttl_secs() {
            if ttl > MAX_POLICY_CACHE_TTL_SECS {
                return Err(Errors::validation(
                    format!(
                        "interaction policyCacheTtlSecs ({ttl}) exceeds maximum allowed ({MAX_POLICY_CACHE_TTL_SECS})"
                    ),
                ));
            }
        }
        match self {
            Self::Pull(lc) => {
                if matches!(lc.data_access, ProtocolSpec::Kafka(_)) {
                    return Err(Errors::validation(
                        "KAFKA protocol is not supported in PULL mode; use PUSH mode (subscribe)",
                    ));
                }
            }
            Self::Push(lc) => {
                if matches!(lc.unsubscribe, Some(ProtocolSpec::Kafka(_))) {
                    return Err(Errors::validation(
                        "KAFKA push interactions stop the managed consumer automatically; unsubscribe must be null",
                    ));
                }
            }
        }
        Ok(())
    }
}

pub trait KafkaRules {
    fn is_sasl(&self) -> bool;

    /// That its security, its client properties and the authentication fit together.
    fn validate_with_auth(&self, auth: &AuthenticationConfig) -> Outcome<()>;
}

impl KafkaRules for KafkaSpec {
    fn is_sasl(&self) -> bool {
        matches!(
            self.security_protocol,
            KafkaSecurityProtocol::SaslPlaintext | KafkaSecurityProtocol::SaslSsl
        )
    }

    fn validate_with_auth(&self, auth: &AuthenticationConfig) -> Outcome<()> {
        if self.is_sasl() && self.sasl_mechanism.is_none() {
            return Err(Errors::validation(format!(
                "KAFKA securityProtocol {:?} requires saslMechanism to be set",
                self.security_protocol
            )));
        }
        if !self.is_sasl() && self.sasl_mechanism.is_some() {
            return Err(Errors::validation(format!(
                "KAFKA saslMechanism must be omitted when securityProtocol is {:?}",
                self.security_protocol
            )));
        }

        match auth {
            AuthenticationConfig::NoAuth => {
                if self.is_sasl() {
                    return Err(Errors::validation(
                        "KAFKA with NO_AUTH requires securityProtocol PLAINTEXT or SSL",
                    ));
                }
            }
            AuthenticationConfig::BasicAuth(_) => {
                if !self.is_sasl()
                    || !matches!(
                        self.sasl_mechanism,
                        Some(
                            KafkaSaslMechanism::Plain
                                | KafkaSaslMechanism::ScramSha256
                                | KafkaSaslMechanism::ScramSha512
                        )
                    )
                {
                    return Err(Errors::validation(
                        "KAFKA with BASIC_AUTH requires SASL_PLAINTEXT or SASL_SSL and saslMechanism PLAIN, SCRAM_SHA_256, or SCRAM_SHA_512",
                    ));
                }
            }
            AuthenticationConfig::BearerToken { .. } | AuthenticationConfig::OAuth2 { .. } => {
                if !self.is_sasl() || self.sasl_mechanism != Some(KafkaSaslMechanism::Oauthbearer) {
                    return Err(Errors::validation(
                        "KAFKA with BEARER_TOKEN or OAUTH2 requires SASL_PLAINTEXT or SASL_SSL and saslMechanism OAUTHBEARER",
                    ));
                }
            }
            AuthenticationConfig::ApiKey { .. } => {
                return Err(Errors::validation(
                    "API_KEY authentication is not supported for KAFKA protocol; use NO_AUTH, BASIC_AUTH, BEARER_TOKEN, or OAUTH2",
                ));
            }
        }

        if let Some(TemplateMapString::Value(props)) = &self.client_properties {
            for key in props.keys() {
                if key != "__EXTRA__" && !ALLOWED_KAFKA_CLIENT_PROPERTIES.contains(&key.as_str()) {
                    return Err(Errors::validation(format!(
                        "KAFKA clientProperties key '{key}' is not allowed; permitted keys: {}",
                        ALLOWED_KAFKA_CLIENT_PROPERTIES.join(", ")
                    )));
                }
            }
        }

        Ok(())
    }
}
