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

//! Connector template DTOs.
//!
//! A *connector template* is the reusable, parameterised blueprint from which
//! connector instances are created.  It declares:
//!
//! - [`ConnectorMetadata`] — name, version, author, description.
//! - An [`AuthenticationConfig`] section with `{{__PARAM__}}` placeholders.
//! - An [`InteractionConfig`] section with `{{__PARAM__}}` placeholders.
//! - A `parameters` list ([`ParameterDefinition`]) that declares the name, type, and optional
//!   default for every placeholder used in the template.
//!
//! When a template is created the engine validates that every placeholder in
//! the auth/interaction sections has a matching declaration in `parameters`, and
//! vice-versa.
//!
//! [`AuthenticationConfig`]: connector_api::AuthenticationConfig
//! [`InteractionConfig`]: connector_api::InteractionConfig
//! [`ParameterDefinition`]: crate::entities::parameters::ParameterDefinition

pub mod rules;

use common_dsp::eunomia::EUNOMIA_CONNECTOR_CONTEXT_URL;
use serde::{Deserialize, Serialize};
use ymir_core::errors::Outcome;
use ymir_core::types::JsonLdType;

use self::rules::{InteractionRules, KafkaRules};
use crate::entities::parameters::ParameterDefinition;
use connector_api::{AuthenticationConfig, ConnectorMetadata, InteractionConfig, ProtocolSpec};

/// The full connector template: metadata + parameterised auth/interaction + declarations.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectorTemplateDto {
    #[serde(flatten)]
    pub metadata: ConnectorMetadata,
    pub authentication: AuthenticationConfig,
    pub interaction: InteractionConfig,
    /// Declared parameter definitions — every `{{__NAME__}}` placeholder used in
    /// the auth or interaction sections must have a matching entry here.
    pub parameters: Vec<ParameterDefinition>,
}

impl JsonLdType for ConnectorTemplateDto {
    const CONTEXT: &'static str = EUNOMIA_CONNECTOR_CONTEXT_URL;
    const TYPE: &'static str = "ConnectorTemplate";
}

impl ConnectorTemplateDto {
    /// Validates cross-section semantics (interaction constraints and `AuthenticationConfig` ×
    /// `KafkaSpec` SASL compatibility) prior to persisting a template.
    pub fn validate_semantics(&self) -> Outcome<()> {
        self.interaction.validate()?;
        if let InteractionConfig::Push(lc) = &self.interaction {
            if let ProtocolSpec::Kafka(kafka) = &lc.subscribe {
                kafka.validate_with_auth(&self.authentication)?;
            }
        }
        Ok(())
    }

    /// Validates concrete values after instance-time placeholder resolution.
    pub fn validate_resolved(&self) -> Outcome<()> {
        self.validate_semantics()?;
        if let InteractionConfig::Push(lc) = &self.interaction {
            if let ProtocolSpec::Kafka(kafka) = &lc.subscribe {
                kafka.validate_resolved()?;
            }
        }
        Ok(())
    }
}
