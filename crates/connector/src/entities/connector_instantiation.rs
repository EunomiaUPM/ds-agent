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

//! What a user asks for to get a connector instance.

use std::collections::HashMap;

use common_dsp::eunomia::EUNOMIA_CONNECTOR_CONTEXT_URL;
use serde::{Deserialize, Serialize};
use urn::Urn;
use ymir_core::types::access::Visibility;
use ymir_core::types::JsonLdType;

/// Request payload for creating or updating a connector instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorInstantiationDto {
    /// Name of the connector template to instantiate.
    pub template_name: String,
    /// Version of the connector template.
    pub template_version: String,
    /// Distribution this instance belongs to.
    pub distribution_id: Urn,
    /// User-supplied parameter values.  Missing required parameters cause a
    /// validation error; parameters not declared in the template are silently
    /// ignored.
    pub parameters: HashMap<String, serde_json::Value>,
    /// Optional display metadata.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<InstanceMetadataDto>,
    /// When `true` the instance is fully resolved and validated but **not**
    /// persisted.  Used for pre-flight checks.
    #[serde(default)]
    pub dry_run: bool,
    /// Who else sees the instance; private by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<Visibility>,
}

/// A request to set up an instance travels as the instance it asks for.
impl JsonLdType for ConnectorInstantiationDto {
    const CONTEXT: &'static str = EUNOMIA_CONNECTOR_CONTEXT_URL;
    const TYPE: &'static str = "ConnectorInstance";
}

/// Optional human-readable metadata attached to a connector instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceMetadataDto {
    pub description: Option<String>,
    pub owner_id: Option<String>,
}
