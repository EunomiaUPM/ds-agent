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

//! What auth must know of a dataset to grant it: the credentials its governance may look at, which
//! auth asks a peer for. Delivered through an outbox, so a lost notice is retried, and versioned.

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::entities::governance::GovernancePolicy;

#[derive(Debug, Clone, PartialEq)]
pub struct AuthProjection {
    pub resource_id: String,
    /// Credential types worth asking a peer for; auth asks them optionally and the PDP decides.
    pub requirements: Vec<String>,
    pub version: i64,
    pub attempts: i32,
    pub next_attempt_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

impl AuthProjection {
    /// The left operand of a credential constraint.
    const CREDENTIAL_TYPE: &'static str = "credentialType";
    /// Operators that hold when the peer has a credential; `neq` and `isNoneOf` ask for none.
    const ASKING: [&'static str; 3] = ["eq", "isAnyOf", "isAllOf"];

    /// The credential types any permission of `chain` may look at, for discovering or
    /// negotiating, in constraints and refinements at any depth.
    pub fn requirements_of(chain: &[GovernancePolicy]) -> Vec<String> {
        let mut found = Vec::new();
        for policy in chain {
            if let Some(Value::Array(rules)) = policy.content.get("permission") {
                for rule in rules {
                    Self::collect(rule.get("constraint"), &mut found);
                    Self::collect(rule.pointer("/action/refinement"), &mut found);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    fn collect(constraints: Option<&Value>, found: &mut Vec<String>) {
        let items = match constraints {
            Some(Value::Array(items)) => items.as_slice(),
            Some(one @ Value::Object(_)) => std::slice::from_ref(one),
            _ => return,
        };
        for constraint in items {
            for logical in ["and", "or", "xone"] {
                Self::collect(constraint.get(logical), found);
            }
            if !Self::ends_with(constraint.get("leftOperand"), Self::CREDENTIAL_TYPE) {
                continue;
            }
            let operator = constraint.get("operator");
            if !Self::ASKING.iter().any(|op| Self::ends_with(operator, op)) {
                continue;
            }
            match constraint.get("rightOperand") {
                Some(Value::Array(many)) => found.extend(many.iter().filter_map(Self::term)),
                Some(one) => found.extend(Self::term(one)),
                None => {}
            }
        }
    }

    /// A term written as text, or as an object with its `@id`.
    fn term(value: &Value) -> Option<String> {
        match value {
            Value::String(text) => Some(text.clone()),
            other => other.get("@id")?.as_str().map(String::from),
        }
    }

    /// A key such as `eq`, written short, prefixed (`odrl:eq`) or as a full IRI (`/` or `#`).
    fn ends_with(value: Option<&Value>, key: &str) -> bool {
        value.and_then(Value::as_str).is_some_and(|v| {
            v == key
                || [':', '/', '#']
                    .iter()
                    .any(|sep| v.ends_with(&format!("{sep}{key}")))
        })
    }
}
