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

//! The terms of an offer, without its identity: what a request must repeat to take a published
//! offer as it is; different terms make it a counteroffer.

use serde_json::{Map, Value};

pub struct OfferTerms;

impl OfferTerms {
    const RULES: [&'static str; 3] = ["permission", "prohibition", "obligation"];
    const IDENTITY: [&'static str; 7] = [
        "@id", "uid", "@type", "@context", "target", "assigner", "assignee",
    ];

    /// Whether the requested offer keeps the published terms.
    pub fn same(published: &Value, requested: &Value) -> bool {
        Self::RULES
            .iter()
            .all(|rule| Self::rules(published, rule) == Self::rules(requested, rule))
    }

    fn rules(offer: &Value, rule: &str) -> Value {
        let found = offer
            .get(rule)
            .or_else(|| offer.get(format!("odrl:{rule}")));
        match found.cloned() {
            Some(Value::Object(single)) => Self::normal(Value::Array(vec![Value::Object(single)])),
            Some(other) => Self::normal(other),
            None => Value::Array(Vec::new()),
        }
    }

    /// Without identity keys or the `odrl:` prefix; a lone object is a list of one, in order;
    /// numbers and booleans as text, since DSP carries them so.
    fn normal(value: Value) -> Value {
        match value {
            Value::Array(items) => {
                let mut items: Vec<Value> = items.into_iter().map(Self::normal).collect();
                items.sort_by_key(Value::to_string);
                Value::Array(items)
            }
            Value::Object(members) => {
                let mut normal = Map::new();
                for (key, item) in members {
                    let key = key.strip_prefix("odrl:").unwrap_or(&key).to_string();
                    if Self::IDENTITY.contains(&key.as_str()) {
                        continue;
                    }
                    let item = match (
                        Self::RULES.contains(&key.as_str()) || key == "constraint",
                        item,
                    ) {
                        (true, Value::Object(single)) => Value::Array(vec![Value::Object(single)]),
                        (_, other) => other,
                    };
                    normal.insert(key, Self::normal(item));
                }
                Value::Object(normal)
            }
            Value::String(text) => {
                Value::String(text.strip_prefix("odrl:").unwrap_or(&text).to_string())
            }
            Value::Number(number) => Value::String(number.to_string()),
            Value::Bool(flag) => Value::String(flag.to_string()),
            other => other,
        }
    }
}
