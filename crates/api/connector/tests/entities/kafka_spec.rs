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

//! How a Kafka spec is written, and which of its resolved values are sound.

use connector_api::{
    KafkaOffsetReset, KafkaSaslMechanism, KafkaSecurityProtocol, KafkaSpec, TemplateMapString,
    TemplateVecString,
};
use serde_json::json;

#[test]
fn kafka_spec_defaults_to_plaintext_and_latest() {
    let raw = json!({
        "brokers": ["localhost:9092"],
        "topic": "telemetry.events"
    });
    let spec: KafkaSpec = serde_json::from_value(raw).expect("minimal KafkaSpec");
    assert_eq!(spec.security_protocol, KafkaSecurityProtocol::Plaintext);
    assert_eq!(spec.sasl_mechanism, None);
    assert_eq!(spec.auto_offset_reset, KafkaOffsetReset::Latest);
    assert_eq!(spec.group_id, None);
    assert!(spec.client_properties.is_none());

    let out = serde_json::to_value(&spec).unwrap();
    assert_eq!(out["securityProtocol"], "PLAINTEXT");
    assert_eq!(out["autoOffsetReset"], "LATEST");
    assert!(out.get("saslMechanism").is_none());
    assert!(out.get("groupId").is_none());
    assert!(out.get("clientProperties").is_none());
}

#[test]
fn kafka_spec_sasl_mechanisms_round_trip() {
    let cases = [
        ("PLAIN", KafkaSaslMechanism::Plain),
        ("SCRAM_SHA_256", KafkaSaslMechanism::ScramSha256),
        ("SCRAM_SHA_512", KafkaSaslMechanism::ScramSha512),
        ("OAUTHBEARER", KafkaSaslMechanism::Oauthbearer),
    ];

    for (wire, expected_enum) in cases {
        let parsed: KafkaSaslMechanism =
            serde_json::from_value(json!(wire)).expect("valid SASL mechanism");
        assert_eq!(parsed, expected_enum);
        assert_eq!(serde_json::to_value(parsed).unwrap(), json!(wire));
    }
}

#[test]
fn validate_resolved_accepts_valid_brokers_and_topics_including_ipv6() {
    let spec = KafkaSpec {
        brokers: TemplateVecString::Value(vec![
            "redpanda.internal:9092".into(),
            "[::1]:9092".into(),
        ]),
        topic: "iot.sensors_v1-raw".into(),
        group_id: Some("ds-group-1".into()),
        ..Default::default()
    };
    assert!(spec.validate_resolved().is_ok());
}

#[test]
fn validate_resolved_rejects_invalid_brokers() {
    for bad_brokers in [
        vec![],
        vec!["localhost".to_string()],
        vec!["localhost:0".to_string()],
        vec!["localhost:notaport".to_string()],
        vec![":9092".to_string()],
    ] {
        let spec = KafkaSpec {
            brokers: TemplateVecString::Value(bad_brokers.clone()),
            topic: "events".into(),
            ..Default::default()
        };
        assert!(
            spec.validate_resolved().is_err(),
            "expected brokers {bad_brokers:?} to fail validation"
        );
    }
}

#[test]
fn validate_resolved_rejects_invalid_topics_and_empty_group_id() {
    let long_topic = "a".repeat(250);
    for bad_topic in [
        "",
        ".",
        "..",
        "topic/slash",
        "topic space",
        long_topic.as_str(),
    ] {
        let spec = KafkaSpec {
            brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
            topic: bad_topic.to_string(),
            ..Default::default()
        };
        assert!(
            spec.validate_resolved().is_err(),
            "expected topic '{bad_topic}' to fail validation"
        );
    }

    let empty_group = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
        topic: "events".into(),
        group_id: Some("   ".into()),
        ..Default::default()
    };
    assert!(empty_group.validate_resolved().is_err());
}

#[test]
fn validate_resolved_permits_deferred_runtime_placeholders() {
    let spec = KafkaSpec {
        brokers: TemplateVecString::Template("{{__RUNTIME_BROKERS__}}".into()),
        topic: "{{__RUNTIME_TOPIC__}}".into(),
        group_id: Some("{{__RUNTIME_GROUP__}}".into()),
        client_properties: Some(TemplateMapString::Template("{{__RUNTIME_PROPS__}}".into())),
        ..Default::default()
    };
    assert!(spec.validate_resolved().is_ok());

    let unresolved_instance_prop = KafkaSpec {
        brokers: TemplateVecString::Value(vec!["broker:9092".into()]),
        topic: "events".into(),
        client_properties: Some(TemplateMapString::Template("{{__PROPS__}}".into())),
        ..Default::default()
    };
    assert!(unresolved_instance_prop.validate_resolved().is_err());
}
