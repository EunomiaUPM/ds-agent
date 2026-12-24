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

//! Kafka resource specification, security/SASL enums, and the check of its resolved values.

use crate::{TemplateMapString, TemplateString, TemplateVecString};
use serde::{Deserialize, Serialize};
use ymir_core::errors::{Errors, Outcome};

/// Safe allowlist of optional `librdkafka` consumer properties permitted in `KafkaSpec.clientProperties`.
/// Credentials and dynamic library hooks (`plugin.library.paths`, `sasl.*`) are strictly forbidden here.
pub const ALLOWED_KAFKA_CLIENT_PROPERTIES: &[&str] = &[
    "session.timeout.ms",
    "max.poll.interval.ms",
    "fetch.min.bytes",
    "fetch.max.bytes",
];

/// Transport security protocol between the dataplane consumer and the Kafka cluster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KafkaSecurityProtocol {
    #[default]
    Plaintext,
    Ssl,
    SaslPlaintext,
    SaslSsl,
}

/// SASL authentication mechanism paired with `SASL_PLAINTEXT` or `SASL_SSL`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KafkaSaslMechanism {
    #[serde(rename = "PLAIN")]
    Plain,
    #[serde(rename = "SCRAM_SHA_256")]
    ScramSha256,
    #[serde(rename = "SCRAM_SHA_512")]
    ScramSha512,
    #[serde(rename = "OAUTHBEARER")]
    Oauthbearer,
}

/// Starting offset policy when a transfer's consumer group has no committed offset yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KafkaOffsetReset {
    /// Stream new records published after `TransferStart` (default).
    #[default]
    Latest,
    /// Replay retained records from the beginning of the topic.
    Earliest,
}

/// Kafka protocol specification for provider `PUSH` streaming relays (`Kafka -> HTTP sink`).
///
/// All string, list, and map fields support `{{__PARAM__}}` and `{{__RUNTIME_*__}}` placeholders.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaSpec {
    /// Broker bootstrap addresses (e.g. `["broker-1:9092"]` or `"{{__BROKERS__}}"`).
    pub brokers: TemplateVecString,
    /// Source topic name (supports `{{__TOPIC__}}`).
    pub topic: TemplateString,
    /// Optional consumer group ID; defaults at runtime to `ds-{dataplane_id}` per transfer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<TemplateString>,
    /// Wire security mode (`PLAINTEXT` by default).
    #[serde(default)]
    pub security_protocol: KafkaSecurityProtocol,
    /// SASL mechanism (required if and only if `securityProtocol` is `SASL_*`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sasl_mechanism: Option<KafkaSaslMechanism>,
    /// Initial offset behaviour (`LATEST` by default).
    #[serde(default)]
    pub auto_offset_reset: KafkaOffsetReset,
    /// Optional allowlisted `librdkafka` tuning properties.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_properties: Option<TemplateMapString>,
}

impl Default for KafkaSpec {
    fn default() -> Self {
        Self {
            brokers: TemplateVecString::Value(Vec::new()),
            topic: String::new(),
            group_id: None,
            security_protocol: KafkaSecurityProtocol::Plaintext,
            sasl_mechanism: None,
            auto_offset_reset: KafkaOffsetReset::Latest,
            client_properties: None,
        }
    }
}

impl KafkaSpec {
    /// Validates concrete broker addresses, topic naming rules, and `clientProperties` after
    /// instance-time placeholders have been substituted.
    pub fn validate_resolved(&self) -> Outcome<()> {
        match &self.brokers {
            TemplateVecString::Value(brokers) if !brokers.is_empty() => {
                for broker in brokers {
                    if !Self::has_runtime_placeholder(broker) && !Self::is_valid_host_port(broker) {
                        return Err(Errors::validation(format!(
                            "invalid KAFKA broker address '{broker}'; expected 'host:port'"
                        )));
                    }
                }
            }
            TemplateVecString::Template(raw) if Self::has_runtime_placeholder(raw) => {}
            _ => {
                return Err(Errors::validation(
                    "KAFKA brokers list must resolve to at least one 'host:port' entry",
                ));
            }
        }

        if !Self::has_runtime_placeholder(&self.topic) && !Self::is_valid_topic(&self.topic) {
            return Err(Errors::validation(
                format!(
                    "invalid KAFKA topic '{}'; must be 1..=249 chars of [a-zA-Z0-9._-] and not '.' or '..'",
                    self.topic
                ),
            ));
        }

        if let Some(group_id) = &self.group_id {
            if !Self::has_runtime_placeholder(group_id) && group_id.trim().is_empty() {
                return Err(Errors::validation(
                    "KAFKA groupId cannot be empty when specified",
                ));
            }
        }

        match &self.client_properties {
            None => {}
            Some(TemplateMapString::Value(props)) => {
                for key in props.keys() {
                    if !ALLOWED_KAFKA_CLIENT_PROPERTIES.contains(&key.as_str()) {
                        return Err(Errors::validation(format!(
                            "KAFKA clientProperties key '{key}' is not allowed; permitted keys: {}",
                            ALLOWED_KAFKA_CLIENT_PROPERTIES.join(", ")
                        )));
                    }
                }
            }
            Some(TemplateMapString::Template(raw)) if Self::has_runtime_placeholder(raw) => {}
            Some(TemplateMapString::Template(raw)) => {
                return Err(Errors::validation(format!(
                    "unresolved KAFKA clientProperties placeholder '{raw}'"
                )));
            }
        }

        Ok(())
    }

    fn has_runtime_placeholder(s: &str) -> bool {
        s.contains("{{__RUNTIME_")
    }

    fn is_valid_host_port(s: &str) -> bool {
        let trimmed = s.trim();
        let Some((host, port_str)) = trimmed.rsplit_once(':') else {
            return false;
        };
        let host = host.trim_start_matches('[').trim_end_matches(']');
        if host.is_empty() || host.chars().any(char::is_whitespace) {
            return false;
        }
        matches!(port_str.parse::<u16>(), Ok(p) if p >= 1)
    }

    fn is_valid_topic(topic: &str) -> bool {
        if topic.is_empty() || topic.len() > 249 || topic == "." || topic == ".." {
            return false;
        }
        topic
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    }
}
