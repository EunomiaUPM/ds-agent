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

//! [`OdrlPolicy`] to compact JSON-LD in ODRL's context; reading it back gives the same policy.

use common_dsp::odrl::ODRL_CONTEXT_URL;
use serde_json::{json, Map, Value};

use crate::odrl::model::{
    ConflictStrategy, OdrlConstraint, OdrlPolicy, OdrlRule, PolicyKind, RightOperand,
};
use crate::odrl::vocab::OdrlVocab;

/// Writes ODRL policies.
pub struct OdrlWriter;

impl OdrlWriter {
    pub fn write(policy: &OdrlPolicy) -> Value {
        let mut out = Map::new();
        out.insert("@context".into(), json!(ODRL_CONTEXT_URL));
        if let Some(id) = &policy.id {
            out.insert("@id".into(), json!(id));
        }
        let kind = match policy.kind {
            PolicyKind::Set => "Set",
            PolicyKind::Offer => "Offer",
            PolicyKind::Agreement => "Agreement",
        };
        out.insert("@type".into(), json!(kind));
        if !policy.profiles.is_empty() {
            out.insert("profile".into(), json!(policy.profiles));
        }
        Self::parties(&mut out, &policy.target, &policy.assigner, &policy.assignee);
        if let Some(conflict) = policy.conflict {
            let name = match conflict {
                ConflictStrategy::Perm => "perm",
                ConflictStrategy::Prohibit => "prohibit",
                ConflictStrategy::Invalid => "invalid",
            };
            out.insert("conflict".into(), json!(Self::term(&OdrlVocab::odrl(name))));
        }
        for (name, rules) in [
            ("permission", &policy.permissions),
            ("prohibition", &policy.prohibitions),
            ("obligation", &policy.obligations),
        ] {
            if !rules.is_empty() {
                out.insert(
                    name.into(),
                    Value::Array(rules.iter().map(Self::rule).collect()),
                );
            }
        }
        for (predicate, value) in &policy.extra {
            out.insert(predicate.clone(), value.clone());
        }
        Value::Object(out)
    }

    fn parties(
        out: &mut Map<String, Value>,
        target: &Option<String>,
        assigner: &Option<String>,
        assignee: &Option<String>,
    ) {
        for (name, value) in [
            ("target", target),
            ("assigner", assigner),
            ("assignee", assignee),
        ] {
            if let Some(iri) = value {
                out.insert(name.into(), json!(iri));
            }
        }
    }

    fn rule(rule: &OdrlRule) -> Value {
        let mut out = Map::new();
        let action = if rule.refinements.is_empty() {
            json!(Self::term(&rule.action))
        } else {
            json!({
                OdrlVocab::RDF_VALUE: {"@id": Self::term(&rule.action)},
                "refinement": rule.refinements.iter().map(Self::constraint).collect::<Vec<_>>(),
            })
        };
        out.insert("action".into(), action);
        Self::parties(&mut out, &rule.target, &rule.assigner, &rule.assignee);
        if !rule.constraints.is_empty() {
            out.insert(
                "constraint".into(),
                Value::Array(rule.constraints.iter().map(Self::constraint).collect()),
            );
        }
        for (predicate, values) in &rule.extra {
            out.insert(predicate.clone(), Value::Array(values.clone()));
        }
        Value::Object(out)
    }

    fn constraint(constraint: &OdrlConstraint) -> Value {
        match constraint {
            OdrlConstraint::And(items) => {
                json!({ "and": items.iter().map(Self::constraint).collect::<Vec<_>>() })
            }
            OdrlConstraint::Or(items) => {
                json!({ "or": items.iter().map(Self::constraint).collect::<Vec<_>>() })
            }
            OdrlConstraint::Xone(items) => {
                json!({ "xone": items.iter().map(Self::constraint).collect::<Vec<_>>() })
            }
            OdrlConstraint::Atomic {
                left_operand,
                operator,
                right_operand,
                ..
            } => json!({
                "leftOperand": Self::term(left_operand),
                "operator": Self::term(operator),
                "rightOperand": Self::right_operand(right_operand),
            }),
        }
    }

    fn right_operand(right: &RightOperand) -> Value {
        match right {
            RightOperand::Literal {
                value,
                datatype: None,
            } => value.clone(),
            RightOperand::Literal {
                value,
                datatype: Some(t),
            } => json!({ "@value": value, "@type": t }),
            RightOperand::Iri(iri) => json!({ "@id": iri }),
            RightOperand::List(items) => {
                Value::Array(items.iter().map(Self::right_operand).collect())
            }
        }
    }

    /// ODRL terms as `odrl:` names, which ODRL's context expands; other IRIs whole.
    fn term(iri: &str) -> String {
        match iri.strip_prefix(OdrlVocab::ODRL) {
            Some(local) => format!("odrl:{local}"),
            None => iri.to_string(),
        }
    }
}
