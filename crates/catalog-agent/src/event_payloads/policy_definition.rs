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

use events::{EntityRef, EventCategory, EventPayloadTrait, ResourceAction, Topic};
use serde::{Deserialize, Serialize};

/// Redacted ODRL policy summary emitted by catalog/policy services.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyDefinitionPayload {
    pub action: ResourceAction,
    pub policy_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub permission_count: usize,
    pub prohibition_count: usize,
    pub obligation_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_digest: Option<String>,
}

impl EventPayloadTrait for PolicyDefinitionPayload {
    const TOPIC: &'static str = "policies:updated";
    const PAYLOAD_TYPE: &'static str = "dataspace.policy_definition.v1";
    const CATEGORY: EventCategory = EventCategory::ResourceChange;
    const CRATE_NAME: &'static str = "catalog_agent";

    fn topic(&self) -> Topic {
        Topic::new(format!("policies:{}", self.action.as_str())).expect("valid static policy topic")
    }

    fn subject(&self) -> Option<EntityRef> {
        Some(EntityRef::new("policy", &self.policy_id))
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.policy_id.clone())
    }
}
