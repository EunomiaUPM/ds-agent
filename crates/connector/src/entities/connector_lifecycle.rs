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

/// Connector instance or template lifecycle change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectorLifecyclePayload {
    pub action: ResourceAction,
    /// `instance` or `template`.
    pub connector_kind: String,
    pub connector_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

impl EventPayloadTrait for ConnectorLifecyclePayload {
    const TOPIC: &'static str = "connectors:updated";
    const PAYLOAD_TYPE: &'static str = "dataspace.connector.v1";
    const CATEGORY: EventCategory = EventCategory::ResourceChange;
    const CRATE_NAME: &'static str = "connector";

    fn topic(&self) -> Topic {
        Topic::new(format!(
            "connector_{}s:{}",
            self.connector_kind,
            self.action.as_str()
        ))
        .unwrap_or_else(|_| Topic::new(Self::TOPIC).expect("valid static connector topic"))
    }

    fn subject(&self) -> Option<EntityRef> {
        Some(EntityRef::new(
            format!("connector_{}", self.connector_kind),
            &self.connector_id,
        ))
    }

    fn correlation_id(&self) -> Option<String> {
        Some(self.connector_id.clone())
    }
}
