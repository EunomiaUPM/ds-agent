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

//! Which security, authentication, client properties and interactions a Kafka template may have.

use std::collections::HashMap;

use connector::entities::connector_template::rules::{InteractionRules, KafkaRules};
use connector_api::{
    AuthenticationConfig, InteractionConfig, KafkaSaslMechanism, KafkaSecurityProtocol, KafkaSpec,
    TemplateMapString, TemplateVecString,
};
use serde_json::json;

fn sample_basic_auth() -> AuthenticationConfig {
    serde_json::from_value(json!({
        "type": "BASIC_AUTH",
        "username": "alice",
        "password": { "type": "PLAIN", "content": "s3cret" }
    }))
    .unwrap()
}

fn sample_bearer_auth() -> AuthenticationConfig {
    serde_json::from_value(json!({
        "type": "BEARER_TOKEN",
        "token": { "type": "PLAIN", "content": "jwt-token" }
    }))
    .unwrap()
}

fn sample_oauth2_auth() -> AuthenticationConfig {
    serde_json::from_value(json!({
        "type": "OAUTH2",
        "grantType": { "type": "CLIENT_CREDENTIALS" },
        "tokenUrl": "https://idp.example.com/oauth/token",
        "clientId": "dataplane-client",
        "clientSecret": { "type": "PLAIN", "content": "secret" },
        "scopes": ["kafka.read"]
    }))
    .unwrap()
}

fn sample_api_key_auth() -> AuthenticationConfig {
    serde_json::from_value(json!({
        "type": "API_KEY",
        "location": "HEADER",
        "key": "X-Api-Key",
        "value": { "type": "PLAIN", "content": "abc" }
    }))
    .unwrap()
}

#[test]
fn no_auth_accepts_plaintext_and_ssl_but_rejects_sasl() {
    let mut spec = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
        topic: "sensors".into(),
        ..Default::default()
    };
    assert!(spec
        .validate_with_auth(&AuthenticationConfig::NoAuth)
        .is_ok());

    spec.security_protocol = KafkaSecurityProtocol::Ssl;
    assert!(spec
        .validate_with_auth(&AuthenticationConfig::NoAuth)
        .is_ok());

    spec.security_protocol = KafkaSecurityProtocol::SaslSsl;
    spec.sasl_mechanism = Some(KafkaSaslMechanism::Plain);
    assert!(spec
        .validate_with_auth(&AuthenticationConfig::NoAuth)
        .is_err());
}

#[test]
fn basic_auth_accepts_plain_and_scram_over_sasl() {
    let auth = sample_basic_auth();
    for proto in [
        KafkaSecurityProtocol::SaslPlaintext,
        KafkaSecurityProtocol::SaslSsl,
    ] {
        for mech in [
            KafkaSaslMechanism::Plain,
            KafkaSaslMechanism::ScramSha256,
            KafkaSaslMechanism::ScramSha512,
        ] {
            let spec = KafkaSpec {
                brokers: TemplateVecString::Value(vec!["broker:9093".into()]),
                topic: "orders".into(),
                security_protocol: proto,
                sasl_mechanism: Some(mech),
                ..Default::default()
            };
            assert!(
                spec.validate_with_auth(&auth).is_ok(),
                "expected {proto:?} + {mech:?} to succeed with BASIC_AUTH"
            );
        }
    }
}

#[test]
fn basic_auth_rejects_non_sasl_or_oauthbearer() {
    let auth = sample_basic_auth();
    let non_sasl = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
        topic: "orders".into(),
        security_protocol: KafkaSecurityProtocol::Plaintext,
        ..Default::default()
    };
    assert!(non_sasl.validate_with_auth(&auth).is_err());

    let wrong_mech = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9093".into()]),
        topic: "orders".into(),
        security_protocol: KafkaSecurityProtocol::SaslSsl,
        sasl_mechanism: Some(KafkaSaslMechanism::Oauthbearer),
        ..Default::default()
    };
    assert!(wrong_mech.validate_with_auth(&auth).is_err());
}

#[test]
fn bearer_token_and_oauth2_require_sasl_oauthbearer() {
    let ok_spec = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9093".into()]),
        topic: "events".into(),
        security_protocol: KafkaSecurityProtocol::SaslSsl,
        sasl_mechanism: Some(KafkaSaslMechanism::Oauthbearer),
        ..Default::default()
    };
    assert!(ok_spec.validate_with_auth(&sample_bearer_auth()).is_ok());
    assert!(ok_spec.validate_with_auth(&sample_oauth2_auth()).is_ok());

    let bad_spec = KafkaSpec {
        sasl_mechanism: Some(KafkaSaslMechanism::ScramSha256),
        ..ok_spec
    };
    assert!(bad_spec.validate_with_auth(&sample_bearer_auth()).is_err());
    assert!(bad_spec.validate_with_auth(&sample_oauth2_auth()).is_err());
}

#[test]
fn api_key_auth_is_rejected_for_kafka() {
    let spec = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
        topic: "events".into(),
        ..Default::default()
    };
    let err = spec.validate_with_auth(&sample_api_key_auth()).unwrap_err();
    assert!(format!("{err:#}").contains("API_KEY"));
}

#[test]
fn sasl_mechanism_presence_must_match_security_protocol() {
    let missing_mech = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9093".into()]),
        topic: "events".into(),
        security_protocol: KafkaSecurityProtocol::SaslPlaintext,
        sasl_mechanism: None,
        ..Default::default()
    };
    assert!(missing_mech
        .validate_with_auth(&sample_basic_auth())
        .is_err());

    let stray_mech = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
        topic: "events".into(),
        security_protocol: KafkaSecurityProtocol::Plaintext,
        sasl_mechanism: Some(KafkaSaslMechanism::Plain),
        ..Default::default()
    };
    assert!(stray_mech
        .validate_with_auth(&AuthenticationConfig::NoAuth)
        .is_err());
}

#[test]
fn interaction_rejects_kafka_in_pull_mode() {
    let raw = json!({
        "mode": "PULL",
        "dataAccess": {
            "protocol": "KAFKA",
            "brokers": ["localhost:9092"],
            "topic": "events"
        }
    });
    let cfg: InteractionConfig = serde_json::from_value(raw).unwrap();
    let err = cfg.validate().unwrap_err();
    assert!(format!("{err:#}").contains("PULL"));
}

#[test]
fn interaction_rejects_kafka_in_push_unsubscribe() {
    let raw = json!({
        "mode": "PUSH",
        "subscribe": {
            "protocol": "KAFKA",
            "brokers": ["localhost:9092"],
            "topic": "events"
        },
        "unsubscribe": {
            "protocol": "KAFKA",
            "brokers": ["localhost:9092"],
            "topic": "events"
        }
    });
    let cfg: InteractionConfig = serde_json::from_value(raw).unwrap();
    let err = cfg.validate().unwrap_err();
    assert!(format!("{err:#}").contains("unsubscribe"));
}

#[test]
fn client_properties_allowlist_accepts_safe_keys_and_blocks_dangerous_keys() {
    let mut allowed = HashMap::new();
    allowed.insert("session.timeout.ms".to_string(), "10000".to_string());
    allowed.insert("max.poll.interval.ms".to_string(), "300000".to_string());
    allowed.insert("fetch.min.bytes".to_string(), "1".to_string());
    allowed.insert("fetch.max.bytes".to_string(), "1048576".to_string());

    let ok_spec = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
        topic: "events".into(),
        client_properties: Some(TemplateMapString::Value(allowed)),
        ..Default::default()
    };
    assert!(ok_spec
        .validate_with_auth(&AuthenticationConfig::NoAuth)
        .is_ok());
    assert!(ok_spec.validate_resolved().is_ok());

    for forbidden in [
        "plugin.library.paths",
        "sasl.password",
        "bootstrap.servers",
        "ssl.ca.location",
    ] {
        let mut bad = HashMap::new();
        bad.insert(forbidden.to_string(), "injected".to_string());
        let bad_spec = KafkaSpec {
            brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
            topic: "events".into(),
            client_properties: Some(TemplateMapString::Value(bad)),
            ..Default::default()
        };
        assert!(
            bad_spec
                .validate_with_auth(&AuthenticationConfig::NoAuth)
                .is_err(),
            "expected {forbidden} to be rejected in validate_with_auth"
        );
        assert!(
            bad_spec.validate_resolved().is_err(),
            "expected {forbidden} to be rejected in validate_resolved"
        );
    }
}
