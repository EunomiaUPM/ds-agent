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

//! ConnectorTemplateDto: the checks that need its authentication and its interaction together.

use connector::entities::connector_template::ConnectorTemplateDto;
use connector_api::{
    AuthenticationConfig, BasicAuthConfig, ConnectorMetadata, InteractionConfig, ProtocolSpec,
    SecretSource, SecretString,
};
use serde_json::json;

/// A Kafka push template with SASL credentials is sound, as declared and once resolved.
#[test]
fn connector_template_dto_validates_end_to_end_semantics_and_resolved() {
    let dto = ConnectorTemplateDto {
        metadata: ConnectorMetadata {
            name: Some("kafka-telemetry".into()),
            author: Some("UPM".into()),
            description: Some("Kafka push stream".into()),
            version: Some("1.0.0".into()),
            created_at: None,
        },
        authentication: AuthenticationConfig::BasicAuth(BasicAuthConfig {
            username: "user".into(),
            password: SecretString {
                source: SecretSource::Plain("secret".into()),
            },
        }),
        interaction: serde_json::from_value(json!({
            "mode": "PUSH",
            "lifetime": "INFINITE",
            "maxRetries": 3,
            "subscribe": {
                "protocol": "KAFKA",
                "brokers": ["redpanda:9092"],
                "topic": "telemetry.v1",
                "securityProtocol": "SASL_SSL",
                "saslMechanism": "SCRAM_SHA_256",
                "autoOffsetReset": "EARLIEST"
            },
            "unsubscribe": null
        }))
        .unwrap(),
        parameters: vec![],
    };

    assert!(dto.validate_semantics().is_ok());
    assert!(dto.validate_resolved().is_ok());

    if let InteractionConfig::Push(lc) = &dto.interaction {
        assert!(matches!(&lc.subscribe, ProtocolSpec::Kafka(_)));
    } else {
        panic!("expected Push interaction");
    }
}
