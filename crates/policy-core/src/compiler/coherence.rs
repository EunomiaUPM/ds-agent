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

//! The checks a compiled policy passes as a whole: its size, rules that cannot hold, one validity
//! window per offer and the connector's limits.

use std::cmp::Ordering;

use chrono::{DateTime, TimeDelta, Utc};

use policy_spi::compiled::{CompiledConstraint, CompiledPolicy, CompiledRule};
use policy_spi::entities::Value;
use policy_spi::extensions::PolicyExtensions;
use policy_spi::odrl::{OdrlConstraint, OdrlPolicy, OdrlRule, OdrlVocab, PolicyKind};

/// Lower and upper bounds a rule puts on one left operand; `true` marks a strict bound.
#[derive(Default)]
struct Bounds {
    lower: Option<(Value, bool)>,
    upper: Option<(Value, bool)>,
    equal: Vec<Value>,
    unequal: Vec<Value>,
}

impl Bounds {
    fn add(&mut self, operator: &str, value: &Value) {
        match operator {
            "odrl:lt" => Self::tighten(&mut self.upper, value, true, Ordering::Less),
            "odrl:lteq" => Self::tighten(&mut self.upper, value, false, Ordering::Less),
            "odrl:gt" => Self::tighten(&mut self.lower, value, true, Ordering::Greater),
            "odrl:gteq" => Self::tighten(&mut self.lower, value, false, Ordering::Greater),
            "odrl:eq" => self.equal.push(value.clone()),
            "odrl:neq" => self.unequal.push(value.clone()),
            _ => {}
        }
    }

    /// Keeps the tighter bound: the smaller upper, the greater lower; strict wins a tie.
    fn tighten(bound: &mut Option<(Value, bool)>, value: &Value, strict: bool, tighter: Ordering) {
        let replace = match bound {
            None => true,
            Some((current, current_strict)) => match value.compare(current) {
                Some(order) if order == tighter => true,
                Some(Ordering::Equal) => strict && !*current_strict,
                _ => false,
            },
        };
        if replace {
            *bound = Some((value.clone(), strict));
        }
    }

    fn admits(&self, value: &Value) -> bool {
        let above = self.lower.as_ref().is_none_or(|(low, strict)| {
            matches!(value.compare(low), Some(Ordering::Greater))
                || (!strict && value.compare(low) == Some(Ordering::Equal))
        });
        let below = self.upper.as_ref().is_none_or(|(high, strict)| {
            matches!(value.compare(high), Some(Ordering::Less))
                || (!strict && value.compare(high) == Some(Ordering::Equal))
        });
        above && below && !self.unequal.contains(value)
    }

    /// No value can meet every bound.
    fn empty(&self) -> bool {
        if let Some(first) = self.equal.first() {
            return self.equal.iter().any(|v| v != first) || !self.admits(first);
        }
        match (&self.lower, &self.upper) {
            (Some((low, low_strict)), Some((high, high_strict))) => match low.compare(high) {
                Some(Ordering::Greater) => true,
                Some(Ordering::Equal) => *low_strict || *high_strict || self.unequal.contains(low),
                _ => false,
            },
            _ => false,
        }
    }
}

pub(super) struct Coherence;

impl Coherence {
    pub(super) const MAX_RULES: usize = 64;
    pub(super) const MAX_CONSTRAINTS: usize = 256;
    pub(super) const MAX_DEPTH: usize = 8;

    /// Why the policy is too large to evaluate, if it is.
    pub(super) fn too_large(policy: &OdrlPolicy) -> Option<String> {
        let rules: Vec<&OdrlRule> = policy
            .permissions
            .iter()
            .chain(&policy.prohibitions)
            .chain(&policy.obligations)
            .collect();
        let count = rules.len();
        if count > Self::MAX_RULES {
            return Some(format!("{count} rules, more than {}", Self::MAX_RULES));
        }
        let (mut atoms, mut depth) = (0, 0);
        for rule in rules {
            atoms += rule.extra.values().map(Vec::len).sum::<usize>();
            for constraint in rule.constraints.iter().chain(&rule.refinements) {
                let (a, d) = Self::measure(constraint);
                atoms += a;
                depth = depth.max(d);
            }
        }
        if atoms > Self::MAX_CONSTRAINTS {
            return Some(format!(
                "{atoms} constraints, more than {}",
                Self::MAX_CONSTRAINTS
            ));
        }
        (depth > Self::MAX_DEPTH).then(|| {
            format!(
                "constraints nested {depth} deep, more than {}",
                Self::MAX_DEPTH
            )
        })
    }

    fn measure(constraint: &OdrlConstraint) -> (usize, usize) {
        match constraint {
            OdrlConstraint::Atomic { .. } => (1, 1),
            OdrlConstraint::And(items)
            | OdrlConstraint::Or(items)
            | OdrlConstraint::Xone(items) => items
                .iter()
                .map(Self::measure)
                .fold((0, 1), |(a, d), (ia, id)| (a + ia, d.max(id + 1))),
        }
    }

    /// The left operands whose bounds in this rule leave no value; one that measures a set
    /// holds several values at once and is skipped.
    pub(super) fn contradictions(
        rule: &CompiledRule,
        extensions: &PolicyExtensions,
    ) -> Vec<String> {
        let mut atoms = Vec::new();
        Self::conjuncts(rule.constraint(), extensions, &mut atoms);
        let mut by_operand: Vec<(&str, Bounds)> = Vec::new();
        for (left, operator, value) in atoms {
            let at = match by_operand.iter().position(|(l, _)| *l == left) {
                Some(at) => at,
                None => {
                    by_operand.push((left, Bounds::default()));
                    by_operand.len() - 1
                }
            };
            by_operand[at].1.add(operator, value);
        }
        by_operand
            .into_iter()
            .filter(|(_, bounds)| bounds.empty())
            .map(|(left, _)| left.to_string())
            .collect()
    }

    /// Atomic constraints over one value that must all hold: those under nested ands, not under
    /// an or.
    fn conjuncts<'a>(
        constraint: &'a CompiledConstraint,
        extensions: &PolicyExtensions,
        out: &mut Vec<(&'a str, &'a str, &'a Value)>,
    ) {
        match constraint {
            CompiledConstraint::Atomic {
                left_operand,
                operator,
                right_operand,
                measure,
            } => {
                let is_set = measure
                    .as_ref()
                    .and_then(|m| extensions.resolve_measure(m))
                    .is_some_and(|piece| piece.measures_set());
                if !is_set {
                    out.push((left_operand, operator, right_operand));
                }
            }
            CompiledConstraint::And(items) => items
                .iter()
                .for_each(|c| Self::conjuncts(c, extensions, out)),
            CompiledConstraint::Or(_) | CompiledConstraint::Xone(_) => {}
        }
    }

    /// How many different windows the permissions of an offer open; an agreement takes one.
    pub(super) fn windows(policy: &CompiledPolicy) -> usize {
        if policy.kind() != PolicyKind::Offer {
            return 0;
        }
        let reference = DateTime::<Utc>::UNIX_EPOCH;
        let mut ends: Vec<DateTime<Utc>> = policy
            .permissions()
            .iter()
            .filter_map(|rule| rule.constraint().window_end(reference))
            .collect();
        ends.sort();
        ends.dedup();
        ends.len()
    }

    /// The `sinceAgreement` bounds longer than the connector lets an agreement hold.
    pub(super) fn beyond(policy: &CompiledPolicy, max: TimeDelta) -> Vec<TimeDelta> {
        let mut found = Vec::new();
        for rule in policy.permissions().iter().chain(policy.prohibitions()) {
            Self::durations(rule.constraint(), &mut found);
        }
        found.retain(|d| *d > max);
        found
    }

    fn durations(constraint: &CompiledConstraint, out: &mut Vec<TimeDelta>) {
        match constraint {
            CompiledConstraint::Atomic {
                left_operand,
                right_operand: Value::Duration(d),
                ..
            } if left_operand == OdrlVocab::SINCE_AGREEMENT => out.push(*d),
            CompiledConstraint::Atomic { .. } => {}
            CompiledConstraint::And(items)
            | CompiledConstraint::Or(items)
            | CompiledConstraint::Xone(items) => items.iter().for_each(|c| Self::durations(c, out)),
        }
    }
}
