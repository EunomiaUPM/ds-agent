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

//! JSON-LD to [`OdrlPolicy`], through the expanded document; contexts are embedded (DSP, ODRL).

use std::collections::BTreeMap;

use common_dsp::odrl::ODRL_CONTEXT_URL;
use common_rdf::dsp::DspProfile;
use common_rdf::{ExpandedDoc, RdfNode};
use serde_json::{json, Value};
use ymir_core::errors::{BadFormat, Errors, Outcome};

use crate::odrl::model::{
    ConflictStrategy, OdrlConstraint, OdrlPolicy, OdrlRule, PolicyKind, RightOperand,
};
use crate::odrl::vocab::OdrlVocab;

/// Reads ODRL policies.
pub struct OdrlReader;

impl OdrlReader {
    /// A policy in compact or expanded JSON-LD; without `@context`, ODRL's is assumed. A name its
    /// context does not define is read as undefined, so a misspelt limit is never just dropped.
    pub async fn read(document: &Value) -> Outcome<OdrlPolicy> {
        let document = match document {
            Value::Object(map) => {
                let mut map = map.clone();
                let mut contexts = vec![json!({ "@vocab": OdrlVocab::UNDEFINED })];
                match map.remove("@context") {
                    None => contexts.push(json!(ODRL_CONTEXT_URL)),
                    Some(Value::Array(many)) => contexts.extend(many),
                    Some(one) => contexts.push(one),
                }
                map.insert("@context".into(), Value::Array(contexts));
                Value::Object(map)
            }
            other => other.clone(),
        };
        let expanded = DspProfile::shared().expand_only(&document).await?;
        Self::read_expanded(&expanded)
    }

    /// A policy already expanded.
    pub fn read_expanded(expanded: &Value) -> Outcome<OdrlPolicy> {
        let doc =
            ExpandedDoc::new(expanded).ok_or_else(|| Self::bad("not an expanded document"))?;
        let (node, kind) = doc
            .nodes()
            .find_map(|n| Self::kind(&n).map(|k| (n, k)))
            .ok_or_else(|| {
                Self::bad("no odrl:Set, odrl:Offer or odrl:Agreement in the document")
            })?;
        let mut policy = OdrlPolicy::new(kind);
        policy.id = node.id().map(str::to_string);
        policy.profiles = Self::iris(&node, "profile");
        policy.target = Self::iri(&node, "target");
        policy.assigner = Self::iri(&node, "assigner");
        policy.assignee = Self::iri(&node, "assignee");
        policy.conflict = Self::iri(&node, "conflict")
            .map(|c| Self::conflict(&c))
            .transpose()?;
        policy.permissions = Self::rules(&node, "permission")?;
        policy.prohibitions = Self::rules(&node, "prohibition")?;
        policy.obligations = Self::rules(&node, "obligation")?;
        let known = [
            "profile",
            "target",
            "assigner",
            "assignee",
            "conflict",
            "permission",
            "prohibition",
            "obligation",
        ];
        let (unsupported, extra) = Self::others(&node, &known);
        policy.unsupported = unsupported;
        policy.extra = extra;
        // A refined party or target of the whole policy would narrow every rule of it.
        for party in ["target", "assigner", "assignee"] {
            policy
                .unsupported
                .extend(Self::inline(&node, party).into_iter().map(|(p, _)| p));
        }
        Ok(policy)
    }

    fn kind(node: &RdfNode) -> Option<PolicyKind> {
        [
            ("Set", PolicyKind::Set),
            ("Policy", PolicyKind::Set),
            ("Offer", PolicyKind::Offer),
            ("Agreement", PolicyKind::Agreement),
        ]
        .into_iter()
        .find(|(local, _)| node.has_type(&OdrlVocab::odrl(local)))
        .map(|(_, kind)| kind)
    }

    fn conflict(iri: &str) -> Outcome<ConflictStrategy> {
        match iri.strip_prefix(OdrlVocab::ODRL) {
            Some("perm") => Ok(ConflictStrategy::Perm),
            Some("prohibit") => Ok(ConflictStrategy::Prohibit),
            Some("invalid") => Ok(ConflictStrategy::Invalid),
            _ => Err(Self::bad(&format!("{iri} is not a conflict strategy"))),
        }
    }

    fn rules(node: &RdfNode, predicate: &str) -> Outcome<Vec<OdrlRule>> {
        node.objects(&OdrlVocab::odrl(predicate))
            .map(|r| Self::rule(&r))
            .collect()
    }

    fn rule(node: &RdfNode) -> Outcome<OdrlRule> {
        let refined = node
            .object(&OdrlVocab::odrl("action"))
            .filter(|a| a.count(OdrlVocab::RDF_VALUE) > 0);
        let action = match &refined {
            Some(a) => a
                .values(OdrlVocab::RDF_VALUE)
                .find_map(|v| v.get("@id").and_then(Value::as_str))
                .map(str::to_string),
            None => Self::iri(node, "action"),
        }
        .ok_or_else(|| Self::bad("a rule has no action"))?;
        let mut rule = OdrlRule::new(action);
        rule.target = Self::iri(node, "target");
        rule.assigner = Self::iri(node, "assigner");
        rule.assignee = Self::iri(node, "assignee");
        rule.constraints = Self::constraints(node, "constraint")?;
        let (unsupported, extra) = Self::others(
            node,
            &["action", "target", "assigner", "assignee", "constraint"],
        );
        rule.unsupported = unsupported;
        Self::keep(&mut rule, extra);
        // A refined assignee narrows whom the rule is for, as a constraint on it would.
        for (predicate, value) in Self::inline(node, "assignee") {
            if predicate.starts_with(OdrlVocab::ODRL) {
                rule.unsupported.push(predicate);
            } else {
                Self::keep(&mut rule, BTreeMap::from([(predicate, value)]));
            }
        }
        for party in ["target", "assigner"] {
            rule.unsupported
                .extend(Self::inline(node, party).into_iter().map(|(p, _)| p));
        }
        // A refined action admits only its refinement; any other statement of it is unsupported.
        if let Some(action) = &refined {
            rule.refinements = Self::constraints(action, "refinement")?;
            rule.unsupported.extend(Self::foreign(
                action,
                &["refinement"],
                &[OdrlVocab::RDF_VALUE],
            ));
        } else if let Some(action) = node.object(&OdrlVocab::odrl("action")) {
            rule.unsupported.extend(Self::foreign(&action, &[], &[]));
        }
        Ok(rule)
    }

    /// What is said of a party or target written in place, such as its refinement.
    fn inline(node: &RdfNode, local: &str) -> Vec<(String, Value)> {
        node.values(&OdrlVocab::odrl(local))
            .filter_map(Value::as_object)
            .flatten()
            .filter(|(predicate, _)| !predicate.starts_with('@'))
            .map(|(predicate, value)| (predicate.clone(), value.clone()))
            .collect()
    }

    /// Adds statements of other vocabularies to the rule, value by value.
    fn keep(rule: &mut OdrlRule, extra: BTreeMap<String, Value>) {
        for (predicate, value) in extra {
            let values = rule.extra.entry(predicate).or_default();
            match value {
                Value::Array(items) => values.extend(items),
                one => values.push(one),
            }
        }
    }

    /// Every statement outside ODRL's `known` and the IRIs in `also`, whatever its vocabulary.
    fn foreign(node: &RdfNode, known: &[&str], also: &[&str]) -> Vec<String> {
        let (mut unsupported, extra) = Self::others(node, known);
        unsupported.extend(extra.into_keys().filter(|p| !also.contains(&p.as_str())));
        unsupported
    }

    fn constraints(node: &RdfNode, predicate: &str) -> Outcome<Vec<OdrlConstraint>> {
        node.objects(&OdrlVocab::odrl(predicate))
            .map(|c| Self::constraint(&c))
            .collect()
    }

    fn constraint(node: &RdfNode) -> Outcome<OdrlConstraint> {
        if node.count(&OdrlVocab::odrl("and")) > 0 {
            return Ok(OdrlConstraint::And(Self::constraints(node, "and")?));
        }
        if node.count(&OdrlVocab::odrl("or")) > 0 {
            return Ok(OdrlConstraint::Or(Self::constraints(node, "or")?));
        }
        if node.count(&OdrlVocab::odrl("xone")) > 0 {
            return Ok(OdrlConstraint::Xone(Self::constraints(node, "xone")?));
        }
        let left_operand = Self::iri(node, "leftOperand")
            .ok_or_else(|| Self::bad("a constraint has no leftOperand"))?;
        let operator =
            Self::iri(node, "operator").ok_or_else(|| Self::bad("a constraint has no operator"))?;
        let values: Vec<RightOperand> = node
            .values(&OdrlVocab::odrl("rightOperand"))
            .map(Self::right_operand)
            .collect::<Outcome<_>>()?;
        let right_operand = match values.len() {
            0 => return Err(Self::bad("a constraint has no rightOperand")),
            1 => values
                .into_iter()
                .next()
                .unwrap_or(RightOperand::List(Vec::new())),
            _ => RightOperand::List(values),
        };
        let unsupported = Self::foreign(node, &["leftOperand", "operator", "rightOperand"], &[]);
        Ok(OdrlConstraint::Atomic {
            left_operand,
            operator,
            right_operand,
            unsupported,
        })
    }

    /// One value of a right operand, as expanded JSON-LD.
    pub fn right_operand(value: &Value) -> Outcome<RightOperand> {
        if let Some(id) = value.get("@id").and_then(Value::as_str) {
            return Ok(RightOperand::Iri(id.to_string()));
        }
        if let Some(list) = value.get("@list").and_then(Value::as_array) {
            return Ok(RightOperand::List(
                list.iter()
                    .map(Self::right_operand)
                    .collect::<Outcome<_>>()?,
            ));
        }
        let literal = value
            .get("@value")
            .ok_or_else(|| Self::bad("a rightOperand is neither a literal nor an IRI"))?;
        Ok(RightOperand::Literal {
            value: literal.clone(),
            datatype: value
                .get("@type")
                .and_then(Value::as_str)
                .map(str::to_string),
        })
    }

    fn iri(node: &RdfNode, local: &str) -> Option<String> {
        node.values(&OdrlVocab::odrl(local))
            .find_map(|v| v.get("@id").and_then(Value::as_str))
            .map(str::to_string)
    }

    fn iris(node: &RdfNode, local: &str) -> Vec<String> {
        node.values(&OdrlVocab::odrl(local))
            .filter_map(|v| v.get("@id").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    }

    /// ODRL statements outside `known` (unsupported) and statements of other vocabularies.
    fn others(node: &RdfNode, known: &[&str]) -> (Vec<String>, BTreeMap<String, Value>) {
        let mut unsupported = Vec::new();
        let mut extra = BTreeMap::new();
        for (predicate, value) in node.statements() {
            match predicate.strip_prefix(OdrlVocab::ODRL) {
                Some(local) if known.contains(&local) => {}
                Some(_) => unsupported.push(predicate.to_string()),
                None => {
                    extra.insert(predicate.to_string(), value.clone());
                }
            }
        }
        (unsupported, extra)
    }

    fn bad(message: &str) -> Errors {
        Errors::format(BadFormat::Received, format!("ODRL policy: {message}"))
    }
}
