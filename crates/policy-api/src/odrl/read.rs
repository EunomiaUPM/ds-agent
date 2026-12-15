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

use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use common::dsp_common::rdf::DspProfile;
use common::rdf::{ExpandedDoc, RdfNode};
use serde_json::{json, Value as Json};
use ymir_core::errors::{BadFormat, Errors, Outcome};

use crate::odrl::model::{
    ConflictStrategy, OdrlConstraint, OdrlPolicy, OdrlRule, PolicyKind, RightOperand,
};
use crate::odrl::vocab::Vocab;

/// Reads ODRL policies.
pub struct OdrlReader;

impl OdrlReader {
    /// A policy in compact or expanded JSON-LD; without `@context`, ODRL's is assumed.
    pub async fn read(document: &Json) -> Outcome<OdrlPolicy> {
        let document = match document {
            Json::Object(map) if !map.contains_key("@context") => {
                let mut map = map.clone();
                map.insert("@context".into(), json!(ODRL_CONTEXT_URL));
                Json::Object(map)
            }
            other => other.clone(),
        };
        let expanded = DspProfile::shared().expand_only(&document).await?;
        Self::read_expanded(&expanded)
    }

    /// A policy already expanded.
    pub fn read_expanded(expanded: &Json) -> Outcome<OdrlPolicy> {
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
        let known = [
            "profile",
            "target",
            "assigner",
            "assignee",
            "conflict",
            "permission",
            "prohibition",
        ];
        let (unsupported, extra) = Self::others(&node, &known);
        policy.unsupported = unsupported;
        policy.extra = extra;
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
        .find(|(local, _)| node.has_type(&Vocab::odrl(local)))
        .map(|(_, kind)| kind)
    }

    fn conflict(iri: &str) -> Outcome<ConflictStrategy> {
        match iri.strip_prefix(Vocab::ODRL) {
            Some("perm") => Ok(ConflictStrategy::Perm),
            Some("prohibit") => Ok(ConflictStrategy::Prohibit),
            Some("invalid") => Ok(ConflictStrategy::Invalid),
            _ => Err(Self::bad(&format!("{iri} is not a conflict strategy"))),
        }
    }

    fn rules(node: &RdfNode, predicate: &str) -> Outcome<Vec<OdrlRule>> {
        node.objects(&Vocab::odrl(predicate))
            .map(|r| Self::rule(&r))
            .collect()
    }

    fn rule(node: &RdfNode) -> Outcome<OdrlRule> {
        let refined = node
            .object(&Vocab::odrl("action"))
            .filter(|a| a.count(Vocab::RDF_VALUE) > 0);
        let action = match &refined {
            Some(a) => a
                .values(Vocab::RDF_VALUE)
                .find_map(|v| v.get("@id").and_then(Json::as_str))
                .map(str::to_string),
            None => Self::iri(node, "action"),
        }
        .ok_or_else(|| Self::bad("a rule has no action"))?;
        let mut rule = OdrlRule::new(action);
        rule.target = Self::iri(node, "target");
        rule.assigner = Self::iri(node, "assigner");
        rule.assignee = Self::iri(node, "assignee");
        rule.constraints = Self::constraints(node, "constraint")?;
        let (unsupported, _) = Self::others(
            node,
            &["action", "target", "assigner", "assignee", "constraint"],
        );
        rule.unsupported = unsupported;
        // A refined action admits only its refinement; any other statement of it is unsupported.
        if let Some(action) = &refined {
            rule.refinements = Self::constraints(action, "refinement")?;
            rule.unsupported
                .extend(Self::others(action, &["refinement"]).0);
        } else if let Some(action) = node.object(&Vocab::odrl("action")) {
            rule.unsupported.extend(Self::others(&action, &[]).0);
        }
        Ok(rule)
    }

    fn constraints(node: &RdfNode, predicate: &str) -> Outcome<Vec<OdrlConstraint>> {
        node.objects(&Vocab::odrl(predicate))
            .map(|c| Self::constraint(&c))
            .collect()
    }

    fn constraint(node: &RdfNode) -> Outcome<OdrlConstraint> {
        if node.count(&Vocab::odrl("and")) > 0 {
            return Ok(OdrlConstraint::And(Self::constraints(node, "and")?));
        }
        if node.count(&Vocab::odrl("or")) > 0 {
            return Ok(OdrlConstraint::Or(Self::constraints(node, "or")?));
        }
        if node.count(&Vocab::odrl("xone")) > 0 {
            return Ok(OdrlConstraint::Xone(Self::constraints(node, "xone")?));
        }
        let left_operand = Self::iri(node, "leftOperand")
            .ok_or_else(|| Self::bad("a constraint has no leftOperand"))?;
        let operator =
            Self::iri(node, "operator").ok_or_else(|| Self::bad("a constraint has no operator"))?;
        let values: Vec<RightOperand> = node
            .values(&Vocab::odrl("rightOperand"))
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
        let (unsupported, _) = Self::others(node, &["leftOperand", "operator", "rightOperand"]);
        Ok(OdrlConstraint::Atomic {
            left_operand,
            operator,
            right_operand,
            unsupported,
        })
    }

    fn right_operand(value: &Json) -> Outcome<RightOperand> {
        if let Some(id) = value.get("@id").and_then(Json::as_str) {
            return Ok(RightOperand::Iri(id.to_string()));
        }
        if let Some(list) = value.get("@list").and_then(Json::as_array) {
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
                .and_then(Json::as_str)
                .map(str::to_string),
        })
    }

    fn iri(node: &RdfNode, local: &str) -> Option<String> {
        node.values(&Vocab::odrl(local))
            .find_map(|v| v.get("@id").and_then(Json::as_str))
            .map(str::to_string)
    }

    fn iris(node: &RdfNode, local: &str) -> Vec<String> {
        node.values(&Vocab::odrl(local))
            .filter_map(|v| v.get("@id").and_then(Json::as_str))
            .map(str::to_string)
            .collect()
    }

    /// ODRL statements outside `known` (unsupported) and statements of other vocabularies.
    fn others(node: &RdfNode, known: &[&str]) -> (Vec<String>, BTreeMap<String, Json>) {
        let mut unsupported = Vec::new();
        let mut extra = BTreeMap::new();
        for (predicate, value) in node.statements() {
            match predicate.strip_prefix(Vocab::ODRL) {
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
