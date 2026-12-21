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

use events::{EntityRef, EventCategory, EventPayloadTrait, FlowRefs, ResourceAction, Topic};
use serde::{Deserialize, Serialize};

/// Compact catalog resource lifecycle payload (never dumps full JSON-LD graphs).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogResourcePayload {
    pub action: ResourceAction,
    /// Resource kind segment (`datasets`, `catalogs`, `schemas`, `policy_templates`).
    pub resource_kind: String,
    pub resource_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
}

impl EventPayloadTrait for CatalogResourcePayload {
    const TOPIC: &'static str = "catalog:updated";
    const PAYLOAD_TYPE: &'static str = "dataspace.catalog_resource.v1";
    const CATEGORY: EventCategory = EventCategory::ResourceChange;
    const CRATE_NAME: &'static str = "catalog_agent";

    fn topic(&self) -> Topic {
        Topic::new(format!("{}:{}", self.resource_kind, self.action.as_str()))
            .unwrap_or_else(|_| Topic::new(Self::TOPIC).expect("valid static fallback topic"))
    }

    fn subject(&self) -> Option<EntityRef> {
        Some(EntityRef::new(&self.resource_kind, &self.resource_id))
    }

    fn flow_refs(&self) -> FlowRefs {
        let mut refs = FlowRefs::default();
        if self.resource_kind == "datasets" || self.resource_kind == "resources" {
            refs.dataset_id = Some(self.resource_id.clone());
        }
        refs
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.resource_id.clone())
    }
}
