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

//! A connector instance as it crosses agents: its placeholders filled, all but the runtime ones.

use chrono::{DateTime, FixedOffset};
use common_dsp::eunomia::EUNOMIA_CONNECTOR_CONTEXT_URL;
use serde::{Deserialize, Serialize};
use urn::Urn;
use ymir_core::types::JsonLdType;

use crate::{AuthenticationConfig, InteractionConfig};

/// The template an instance comes from.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorMetadata {
    pub name: Option<String>,
    pub author: Option<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub created_at: Option<DateTime<FixedOffset>>,
}

/// A fully resolved connector instance ready for use by the dataplane.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorInstanceDto {
    pub id: Urn,
    /// Who set the instance up: its keystore entries are the ones its parameters resolve.
    #[serde(default)]
    pub user_id: String,
    #[serde(flatten)]
    pub metadata: ConnectorMetadata,
    /// Resolved authentication configuration (all placeholders substituted).
    pub authentication_config: AuthenticationConfig,
    /// Resolved interaction configuration (all placeholders substituted).
    pub interaction: InteractionConfig,
    pub distribution_id: Urn,
}

impl JsonLdType for ConnectorInstanceDto {
    const CONTEXT: &'static str = EUNOMIA_CONNECTOR_CONTEXT_URL;
    const TYPE: &'static str = "ConnectorInstance";
}
