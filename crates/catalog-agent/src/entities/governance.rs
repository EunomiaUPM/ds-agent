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

//! A governance policy: an ODRL `Set` saying who may see a resource and what hangs from it.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GovernancePolicy {
    pub resource_id: String,
    /// The rules as the owner wrote them; identity and target are added when read.
    pub content: Value,
    pub version: i64,
    pub updated_at: DateTime<Utc>,
}

impl GovernancePolicy {
    /// The document the compiler reads: the stored rules as a `Set` over the resource.
    pub fn document(&self) -> Value {
        let mut document = match &self.content {
            Value::Object(members) => members.clone(),
            _ => serde_json::Map::new(),
        };
        document.insert("@id".into(), Value::String(self.id()));
        document.insert("@type".into(), Value::String("Set".into()));
        document.insert("target".into(), Value::String(self.resource_id.clone()));
        Value::Object(document)
    }

    /// The policy's own id, derived from its resource.
    pub fn id(&self) -> String {
        format!("{}:governance", self.resource_id)
    }
}
