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

//! What a catalog adds to every offer below it: constraints each permission has to meet too,
//! prohibitions and commitments. The main catalog's are the connector's base clauses.

use chrono::{DateTime, Utc};
use common_dsp::odrl::{OdrlMessageConstraint, OdrlObligation, OdrlPermission, OdrlPolicyInfo};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ymir_core::errors::Outcome;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ClauseRules {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraint: Vec<OdrlMessageConstraint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prohibition: Vec<OdrlObligation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub obligation: Vec<OdrlObligation>,
    /// Constraints written with another vocabulary (`ovc:constraint`), also for each permission;
    /// what nothing understands is refused when the clauses are judged.
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl ClauseRules {
    pub fn is_empty(&self) -> bool {
        self.constraint.is_empty()
            && self.prohibition.is_empty()
            && self.obligation.is_empty()
            && self.other.is_empty()
    }

    /// Adds them to an offer's rules; what the offer already says is not repeated.
    pub fn add_to(&self, rules: &mut OdrlPolicyInfo) {
        for permission in rules.permission.iter_mut().flatten() {
            let constraints = permission.constraint.get_or_insert_with(Vec::new);
            for constraint in &self.constraint {
                if !constraints.contains(constraint) {
                    constraints.push(constraint.clone());
                }
            }
            if constraints.is_empty() {
                permission.constraint = None;
            }
            for (member, value) in &self.other {
                Self::join(&mut permission.other, member, value);
            }
        }
        for (list, own) in [
            (&mut rules.prohibition, &self.prohibition),
            (&mut rules.obligation, &self.obligation),
        ] {
            for rule in own {
                let list = list.get_or_insert_with(Vec::new);
                if !list.contains(rule) {
                    list.push(rule.clone());
                }
            }
        }
    }

    /// Adds the values of `member` to those the permission has.
    fn join(members: &mut Map<String, Value>, member: &str, value: &Value) {
        let items = |v: Value| match v {
            Value::Array(items) => items,
            one => vec![one],
        };
        let mut all = members.remove(member).map(items).unwrap_or_default();
        for item in items(value.clone()) {
            if !all.contains(&item) {
                all.push(item);
            }
        }
        members.insert(member.to_string(), Value::Array(all));
    }
}

/// The clauses of one catalog, at most one document per catalog.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogClauses {
    pub catalog_id: String,
    pub content: ClauseRules,
    pub version: i64,
    pub updated_at: DateTime<Utc>,
}

impl CatalogClauses {
    /// The plainest offer under these clauses: if it does not compile, neither do they.
    pub fn document(&self) -> Outcome<Value> {
        let mut rules = OdrlPolicyInfo {
            permission: Some(vec![OdrlPermission {
                action: "use".into(),
                ..OdrlPermission::default()
            }]),
            ..OdrlPolicyInfo::default()
        };
        self.content.add_to(&mut rules);
        let mut document = serde_json::to_value(rules)?;
        document["@id"] = Value::String(format!("{}:clauses", self.catalog_id));
        document["@type"] = Value::String("Offer".into());
        document["target"] = Value::String(self.catalog_id.clone());
        Ok(document)
    }
}
