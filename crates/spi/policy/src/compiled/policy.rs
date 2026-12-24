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

//! Serializable compiled policy plan: an engine-agnostic header (`required_parts`, `state_keys`,
//! `usage_limit`, `per_access`, `commitments`) plus the compiled payload an engine evaluates.

use std::fmt::{self, Display, Formatter};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::entities::{ContextPart, TypedValue, Value};
use crate::odrl::vocab::OdrlVocab;
use crate::odrl::{ConflictStrategy, PolicyKind};

/// Engine identifier for plans compiled into the built-in ODRL IR.
pub const DEFAULT_POLICY_ENGINE_ID: &str = "eunomia-odrl/v1";

/// Serializable descriptor of how an atomic constraint measures its left operand at decision time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MeasureSource {
    /// Registered `policy.left_operand` entry (native, package, or external gRPC PIP).
    Operand { key: String },
    /// Registered `policy.constraint_form` entry reconstructed via `ConstraintFormTrait::bind`.
    Form {
        form: String,
        spec: serde_json::Value,
    },
}

/// What the ODRL compiler read of a policy, for the built-in engine.
#[derive(Debug, Clone)]
pub struct OdrlPlan {
    pub id: String,
    pub kind: PolicyKind,
    pub conflict: ConflictStrategy,
    pub per_access: bool,
    pub required_parts: Vec<ContextPart>,
    pub state_keys: Vec<String>,
    pub permissions: Vec<CompiledRule>,
    pub prohibitions: Vec<CompiledRule>,
    pub commitments: Vec<Commitment>,
}

/// Envelope metadata for an alternative PDP engine storing a custom compiled payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEnginePlan {
    pub id: String,
    pub engine: String,
    pub kind: PolicyKind,
    pub per_access: bool,
    pub required_parts: Vec<ContextPart>,
    pub state_keys: Vec<String>,
    pub usage_limit: Option<u64>,
    pub fixed_valid_until: Option<DateTime<Utc>>,
    pub commitments: Vec<Commitment>,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledPolicy {
    id: String,
    #[serde(default = "CompiledPolicy::default_engine")]
    engine: String,
    kind: PolicyKind,
    conflict: ConflictStrategy,
    permissions: Vec<CompiledRule>,
    prohibitions: Vec<CompiledRule>,
    commitments: Vec<Commitment>,
    per_access: bool,
    #[serde(default)]
    required_parts: Vec<ContextPart>,
    #[serde(default)]
    state_keys: Vec<String>,
    #[serde(default)]
    usage_limit: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fixed_valid_until: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    custom_payload: Option<serde_json::Value>,
}

/// A rule nothing checks: published and signed, and told with every decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commitment {
    kind: CommitmentKind,
    rule: CompiledRule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CommitmentKind {
    Obligation,
    Prohibition,
}

/// A rule over an action key, holding when its constraint does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledRule {
    action: String,
    constraint: CompiledConstraint,
}

/// Keys of the frozen tables and right operands already read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", content = "args", rename_all = "camelCase")]
pub enum CompiledConstraint {
    Atomic {
        #[serde(rename = "leftOperand")]
        left_operand: String,
        operator: String,
        #[serde(
            rename = "rightOperand",
            serialize_with = "TypedValue::serialize_value",
            deserialize_with = "TypedValue::deserialize_value"
        )]
        right_operand: Value,
        /// Descriptor of what measures the left operand; none in a commitment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        measure: Option<MeasureSource>,
    },
    And(Vec<CompiledConstraint>),
    Or(Vec<CompiledConstraint>),
    Xone(Vec<CompiledConstraint>),
}

impl Commitment {
    pub fn new(kind: CommitmentKind, rule: CompiledRule) -> Self {
        Self { kind, rule }
    }

    pub fn kind(&self) -> CommitmentKind {
        self.kind
    }

    pub fn rule(&self) -> &CompiledRule {
        &self.rule
    }
}

impl Display for Commitment {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            CommitmentKind::Obligation => "obligation",
            CommitmentKind::Prohibition => "prohibition",
        };
        write!(f, "{what} {}", self.rule.action)?;
        match &self.rule.constraint {
            CompiledConstraint::And(items) if items.is_empty() => Ok(()),
            constraint => write!(f, ": {constraint}"),
        }
    }
}

impl Display for CompiledConstraint {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let (items, joint) = match self {
            Self::Atomic {
                left_operand,
                operator,
                right_operand,
                ..
            } => {
                let right = match right_operand {
                    Value::Concept(iri) => OdrlVocab::key(iri),
                    other => other.to_string(),
                };
                return write!(f, "{left_operand} {operator} {right}");
            }
            Self::And(items) => (items, " and "),
            Self::Or(items) => (items, " or "),
            Self::Xone(items) => (items, " xor "),
        };
        let items: Vec<String> = items.iter().map(Self::to_string).collect();
        f.write_str(&items.join(joint))
    }
}

impl CompiledPolicy {
    fn default_engine() -> String {
        DEFAULT_POLICY_ENGINE_ID.to_string()
    }

    /// A plan of the built-in engine; its usage limit is read from the permissions.
    pub fn for_odrl(plan: OdrlPlan) -> Self {
        let limits = plan.permissions.iter().map(|r| &r.constraint);
        Self {
            usage_limit: CompiledConstraint::all_limits(limits),
            id: plan.id,
            engine: Self::default_engine(),
            kind: plan.kind,
            conflict: plan.conflict,
            permissions: plan.permissions,
            prohibitions: plan.prohibitions,
            commitments: plan.commitments,
            per_access: plan.per_access,
            required_parts: plan.required_parts,
            state_keys: plan.state_keys,
            fixed_valid_until: None,
            custom_payload: None,
        }
    }

    /// Wraps a custom compiled payload produced by an alternative PDP compiler.
    pub fn for_engine(custom: CustomEnginePlan) -> Self {
        Self {
            id: custom.id,
            engine: custom.engine,
            kind: custom.kind,
            conflict: ConflictStrategy::Invalid,
            permissions: Vec::new(),
            prohibitions: Vec::new(),
            commitments: custom.commitments,
            per_access: custom.per_access,
            required_parts: custom.required_parts,
            state_keys: custom.state_keys,
            usage_limit: custom.usage_limit,
            fixed_valid_until: custom.fixed_valid_until,
            custom_payload: Some(custom.payload),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    /// Identifier of the engine that compiled this plan.
    pub fn engine(&self) -> &str {
        &self.engine
    }

    /// Opaque compiled payload when produced by an alternative engine.
    pub fn custom_payload(&self) -> Option<&serde_json::Value> {
        self.custom_payload.as_ref()
    }

    pub fn kind(&self) -> PolicyKind {
        self.kind
    }

    pub fn conflict(&self) -> ConflictStrategy {
        self.conflict
    }

    pub fn permissions(&self) -> &[CompiledRule] {
        &self.permissions
    }

    pub fn prohibitions(&self) -> &[CompiledRule] {
        &self.prohibitions
    }

    /// What it asks that nothing checks.
    pub fn commitments(&self) -> &[Commitment] {
        &self.commitments
    }

    /// Context parts required by the rules of this plan, so callers fetch only needed PIPs.
    pub fn required_parts(&self) -> &[ContextPart] {
        &self.required_parts
    }

    /// Keys in `runtime_state` read or mutated by this plan (such as `"uses"` for `odrl:count`).
    pub fn state_keys(&self) -> &[String] {
        &self.state_keys
    }

    /// Whether part of it must be decided at each data access.
    pub fn per_access(&self) -> bool {
        self.per_access
    }

    /// The most uses its permissions allow (`count lteq 10` is 10; `count lt 10` is 9); none if unbounded.
    pub fn usage_limit(&self) -> Option<u64> {
        self.usage_limit
    }

    /// Whether some rule reads `odrl:count`, so each use has to be counted.
    pub fn counts_uses(&self) -> bool {
        self.state_keys.iter().any(|k| k == "uses")
    }

    /// When permissions stop holding for an agreement signed at `signed_at`; none if unbounded.
    pub fn valid_until(&self, signed_at: DateTime<Utc>) -> Option<DateTime<Utc>> {
        if let Some(until) = self.fixed_valid_until {
            return Some(until);
        }
        self.permissions
            .iter()
            .map(|rule| rule.constraint.window_end(signed_at))
            .try_fold(None, |latest: Option<DateTime<Utc>>, end| {
                end.map(|end| Some(latest.map_or(end, |l| l.max(end))))
            })
            .flatten()
    }
}

impl CompiledConstraint {
    /// Every left operand label it reads.
    pub fn left_operands<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Atomic { left_operand, .. } => out.push(left_operand),
            Self::And(items) | Self::Or(items) | Self::Xone(items) => {
                items.iter().for_each(|c| c.left_operands(out))
            }
        }
    }

    /// Every measurement source referenced by atomic constraints.
    pub fn measures<'a>(&'a self, out: &mut Vec<(&'a str, &'a MeasureSource)>) {
        match self {
            Self::Atomic {
                left_operand,
                measure,
                ..
            } => out.extend(measure.as_ref().map(|m| (left_operand.as_str(), m))),
            Self::And(items) | Self::Or(items) | Self::Xone(items) => {
                items.iter().for_each(|c| c.measures(out))
            }
        }
    }

    fn count_limit(&self) -> Option<u64> {
        match self {
            Self::Atomic {
                left_operand,
                operator,
                right_operand: Value::Number(n),
                ..
            } if left_operand == OdrlVocab::COUNT && *n >= 0.0 => match operator.as_str() {
                "odrl:lteq" | "odrl:eq" => Some(n.floor() as u64),
                "odrl:lt" => Some((n.ceil() as u64).saturating_sub(1)),
                _ => None,
            },
            Self::Atomic { .. } => None,
            Self::And(items) => items.iter().filter_map(Self::count_limit).min(),
            Self::Or(items) | Self::Xone(items) => Self::all_limits(items.iter()),
        }
    }

    fn all_limits<'a>(alternatives: impl Iterator<Item = &'a Self>) -> Option<u64> {
        let limits: Option<Vec<u64>> = alternatives.map(Self::count_limit).collect();
        limits.and_then(|limits| limits.into_iter().max())
    }

    /// The first instant this constraint stops holding, if time bounds it.
    pub fn window_end(&self, signed_at: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Self::Atomic {
                left_operand,
                operator,
                right_operand,
                ..
            } if matches!(operator.as_str(), "odrl:lt" | "odrl:lteq") => {
                match (left_operand.as_str(), right_operand) {
                    (OdrlVocab::DATE_TIME, Value::DateTime(at)) => Some(*at),
                    (OdrlVocab::SINCE_AGREEMENT, Value::Duration(d)) => Some(signed_at + *d),
                    _ => None,
                }
            }
            Self::Atomic { .. } => None,
            Self::And(items) => items.iter().filter_map(|c| c.window_end(signed_at)).min(),
            Self::Or(items) | Self::Xone(items) => items
                .iter()
                .map(|c| c.window_end(signed_at))
                .collect::<Option<Vec<_>>>()
                .and_then(|ends| ends.into_iter().max()),
        }
    }
}

impl CompiledRule {
    pub fn new(action: String, constraint: CompiledConstraint) -> Self {
        Self { action, constraint }
    }

    pub fn action(&self) -> &str {
        &self.action
    }

    pub fn constraint(&self) -> &CompiledConstraint {
        &self.constraint
    }
}
