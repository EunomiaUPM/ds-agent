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

//! The compiled policy (the IR an engine evaluates). Its fields are private to this crate, so
//! a policy that was not compiled cannot reach an engine.

use std::fmt::{self, Debug, Display, Formatter};
use std::sync::Arc;

use chrono::{DateTime, Utc};

use crate::entities::Value;
use crate::extensions::LeftOperandTrait;
use crate::odrl::vocab::Vocab;
use crate::odrl::{ConflictStrategy, PolicyKind};

#[derive(Debug, Clone)]
pub struct CompiledPolicy {
    pub(crate) id: String,
    pub(crate) kind: PolicyKind,
    pub(crate) conflict: ConflictStrategy,
    pub(crate) permissions: Vec<CompiledRule>,
    pub(crate) prohibitions: Vec<CompiledRule>,
    pub(crate) commitments: Vec<Commitment>,
    pub(crate) per_access: bool,
}

/// A rule nothing checks: published and signed, and told with every decision.
#[derive(Debug, Clone)]
pub struct Commitment {
    pub(crate) kind: CommitmentKind,
    pub(crate) rule: CompiledRule,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitmentKind {
    Obligation,
    Prohibition,
}

/// A rule over an action key, holding when its constraint does.
#[derive(Debug, Clone)]
pub struct CompiledRule {
    pub(crate) action: String,
    pub(crate) constraint: CompiledConstraint,
}

/// Keys of the frozen tables and right operands already read.
#[derive(Debug, Clone)]
pub enum CompiledConstraint {
    Atomic {
        left_operand: String,
        operator: String,
        right_operand: Value,
        /// What measures the left operand; none in a commitment, which nothing measures.
        measure: Option<OperandPiece>,
    },
    And(Vec<CompiledConstraint>),
    Or(Vec<CompiledConstraint>),
    Xone(Vec<CompiledConstraint>),
}

/// The piece that measures a left operand, from the table or bound by a constraint form.
#[derive(Clone)]
pub struct OperandPiece(pub(crate) Arc<dyn LeftOperandTrait>);

impl OperandPiece {
    pub fn piece(&self) -> &dyn LeftOperandTrait {
        self.0.as_ref()
    }
}

impl Debug for OperandPiece {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.0.kind())
    }
}

impl Commitment {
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
                    Value::Concept(iri) => Vocab::key(iri),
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
    pub fn id(&self) -> &str {
        &self.id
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

    /// Whether part of it can only be decided at each data access (a count, the method, a ban
    /// on reading), so whoever moves the data has to enforce it.
    pub fn per_access(&self) -> bool {
        self.per_access
    }

    /// The most uses its permissions allow (`count lt 10` is 10), to reserve against; none if
    /// some permission, or an alternative inside it, holds whatever the count.
    pub fn usage_limit(&self) -> Option<u64> {
        CompiledConstraint::all_limits(self.permissions.iter().map(|r| &r.constraint))
    }

    /// Whether some rule reads `odrl:count`, so each use has to be counted.
    pub fn counts_uses(&self) -> bool {
        let mut operands = Vec::new();
        for rule in self.permissions.iter().chain(&self.prohibitions) {
            rule.constraint.left_operands(&mut operands);
        }
        operands.contains(&Vocab::COUNT)
    }

    /// When the permissions stop holding for an agreement signed at `signed_at`, from
    /// `dateTime` and `sinceAgreement` upper bounds; none if some permission has no end.
    pub fn valid_until(&self, signed_at: DateTime<Utc>) -> Option<DateTime<Utc>> {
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
    /// Every left operand it reads.
    pub fn left_operands<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Atomic { left_operand, .. } => out.push(left_operand),
            Self::And(items) | Self::Or(items) | Self::Xone(items) => {
                items.iter().for_each(|c| c.left_operands(out))
            }
        }
    }

    /// The pieces that measure them.
    pub(crate) fn pieces<'a>(&'a self, out: &mut Vec<(&'a str, &'a dyn LeftOperandTrait)>) {
        match self {
            Self::Atomic {
                left_operand,
                measure,
                ..
            } => out.extend(measure.as_ref().map(|m| (left_operand.as_str(), m.piece()))),
            Self::And(items) | Self::Or(items) | Self::Xone(items) => {
                items.iter().for_each(|c| c.pieces(out))
            }
        }
    }

    /// The most uses this constraint allows, if it bounds them: the tightest of an `and`, the
    /// widest of alternatives that are all bounded.
    fn count_limit(&self) -> Option<u64> {
        match self {
            Self::Atomic {
                left_operand,
                operator,
                right_operand: Value::Number(n),
                ..
            } if left_operand == Vocab::COUNT && *n >= 0.0 => {
                let n = n.floor() as u64;
                match operator.as_str() {
                    "odrl:lt" => Some(n),
                    "odrl:lteq" | "odrl:eq" => Some(n + 1),
                    _ => None,
                }
            }
            Self::Atomic { .. } => None,
            Self::And(items) => items.iter().filter_map(Self::count_limit).min(),
            Self::Or(items) | Self::Xone(items) => Self::all_limits(items.iter()),
        }
    }

    /// The widest limit of some alternatives; none if one of them has none.
    fn all_limits<'a>(alternatives: impl Iterator<Item = &'a Self>) -> Option<u64> {
        let limits: Option<Vec<u64>> = alternatives.map(Self::count_limit).collect();
        limits.and_then(|limits| limits.into_iter().max())
    }
}

impl CompiledConstraint {
    /// The first instant this constraint stops holding, if time bounds it.
    pub(crate) fn window_end(&self, signed_at: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self {
            Self::Atomic {
                left_operand,
                operator,
                right_operand,
                ..
            } if matches!(operator.as_str(), "odrl:lt" | "odrl:lteq") => {
                match (left_operand.as_str(), right_operand) {
                    (Vocab::DATE_TIME, Value::DateTime(at)) => Some(*at),
                    (Vocab::SINCE_AGREEMENT, Value::Duration(d)) => Some(signed_at + *d),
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
    pub fn action(&self) -> &str {
        &self.action
    }

    pub fn constraint(&self) -> &CompiledConstraint {
        &self.constraint
    }
}
