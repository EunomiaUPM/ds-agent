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

//! What auth must know of a dataset to grant it: the credentials its governance asks of a peer.
//! Delivered through an outbox, so a lost notice is retried, and versioned, so a stale one loses.

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::entities::governance::GovernancePolicy;

#[derive(Debug, Clone, PartialEq)]
pub struct AuthProjection {
    pub resource_id: String,
    /// Credential types a peer must hold, all of them (T5 will say whether auth wants more).
    pub requirements: Vec<String>,
    pub version: i64,
    pub attempts: i32,
    pub next_attempt_at: DateTime<Utc>,
    pub sent_at: Option<DateTime<Utc>>,
}

impl AuthProjection {
    /// The left operand of a credential requirement.
    const CREDENTIAL_TYPE: &'static str = "credentialType";

    /// The credential types the permissions of `chain` ask for with `eq` or `isAnyOf`/`isAllOf`.
    pub fn requirements_of(chain: &[GovernancePolicy]) -> Vec<String> {
        let mut found = Vec::new();
        for policy in chain {
            if let Some(Value::Array(rules)) = policy.content.get("permission") {
                for rule in rules {
                    Self::collect(rule.get("constraint"), &mut found);
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }

    fn collect(constraints: Option<&Value>, found: &mut Vec<String>) {
        let Some(Value::Array(constraints)) = constraints else {
            return;
        };
        for constraint in constraints {
            Self::collect(constraint.get("and"), found);
            let left = constraint.get("leftOperand").and_then(Value::as_str);
            if !left.is_some_and(|l| l.ends_with(Self::CREDENTIAL_TYPE)) {
                continue;
            }
            match constraint.get("rightOperand") {
                Some(Value::String(one)) => found.push(one.clone()),
                Some(Value::Array(many)) => {
                    found.extend(many.iter().filter_map(Value::as_str).map(String::from))
                }
                _ => {}
            }
        }
    }
}
