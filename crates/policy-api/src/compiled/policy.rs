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

use chrono::{DateTime, Utc};

use crate::entities::Value;
use crate::odrl::vocab::Vocab;
use crate::odrl::{ConflictStrategy, PolicyKind};

#[derive(Debug, Clone)]
pub struct CompiledPolicy {
    pub(crate) id: String,
    pub(crate) kind: PolicyKind,
    pub(crate) conflict: ConflictStrategy,
    pub(crate) permissions: Vec<CompiledRule>,
    pub(crate) prohibitions: Vec<CompiledRule>,
    pub(crate) per_access: bool,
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
    },
    And(Vec<CompiledConstraint>),
    Or(Vec<CompiledConstraint>),
    Xone(Vec<CompiledConstraint>),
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

    /// Whether part of it can only be decided at each data access (a count, the method, a ban
    /// on reading), so whoever moves the data has to enforce it.
    pub fn per_access(&self) -> bool {
        self.per_access
    }

    /// The most uses its permissions allow (`count lt 10` is 10), to reserve against; none if
    /// no permission counts.
    pub fn usage_limit(&self) -> Option<u64> {
        let mut limits = Vec::new();
        for rule in &self.permissions {
            rule.constraint.count_limits(&mut limits);
        }
        limits.into_iter().min()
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

    /// Every `odrl:count` upper bound in this constraint.
    fn count_limits(&self, out: &mut Vec<u64>) {
        match self {
            Self::Atomic {
                left_operand,
                operator,
                right_operand: Value::Number(n),
            } if left_operand == Vocab::COUNT && *n >= 0.0 => {
                let n = n.floor() as u64;
                match operator.as_str() {
                    "odrl:lt" => out.push(n),
                    "odrl:lteq" | "odrl:eq" => out.push(n + 1),
                    _ => {}
                }
            }
            Self::Atomic { .. } => {}
            Self::And(items) | Self::Or(items) | Self::Xone(items) => {
                items.iter().for_each(|c| c.count_limits(out))
            }
        }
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
