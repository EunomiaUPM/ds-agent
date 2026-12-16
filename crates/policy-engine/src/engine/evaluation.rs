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

//! One evaluation: measures each left operand once, folds constraints with four-valued logic and
//! applies the permit, prohibit and conflict rules of one policy.

use std::collections::{BTreeMap, HashMap};

use policy_api::compiled::{CompiledConstraint, CompiledPolicy, CompiledRule, OperandPiece};
use policy_api::entities::{Decision, Effect, Reason, Truth, Value};
use policy_api::extensions::PolicyExtensions;
use policy_api::odrl::ConflictStrategy;
use policy_api::services::decision::DecisionRequest;

/// What was measured, so a left operand is asked once per request.
enum Measure {
    Value(Value),
    Pending,
    Unknown,
}

pub(crate) struct Evaluation<'a> {
    extensions: &'a PolicyExtensions,
    request: &'a DecisionRequest,
    measured: HashMap<String, Measure>,
    /// Atomic constraints that did not hold, for the reasons.
    failed: Vec<String>,
    /// Left operands of the rules in course that could not be measured.
    unmeasured: Vec<String>,
}

impl<'a> Evaluation<'a> {
    pub(crate) fn new(extensions: &'a PolicyExtensions, request: &'a DecisionRequest) -> Self {
        Self {
            extensions,
            request,
            measured: HashMap::new(),
            failed: Vec::new(),
            unmeasured: Vec::new(),
        }
    }

    /// `None` if the policy permits the action, else why not.
    pub(crate) async fn policy(&mut self, policy: &CompiledPolicy) -> Option<Reason> {
        let pending_allowed = self.request.allows_pending();
        self.failed.clear();
        self.unmeasured.clear();
        let permitted = self
            .rules(policy.permissions())
            .await
            .settle(pending_allowed);
        let denied_by = self.failed.clone();
        let unmeasured = std::mem::take(&mut self.unmeasured);
        let prohibited = self
            .rules(policy.prohibitions())
            .await
            .settle(pending_allowed);
        let action = &self.request.action;
        let reason = |message: String| {
            Some(Reason {
                policy: policy.id().to_string(),
                message,
            })
        };
        let permits = matches!(permitted, Truth::True | Truth::Pending);
        match prohibited {
            Truth::Unknown => {
                return reason(format!(
                    "a prohibition of {action} could not be checked: {}",
                    self.unmeasured.join(", ")
                ))
            }
            Truth::True if !(permits && policy.conflict() == ConflictStrategy::Perm) => {
                return reason(format!("a prohibition of {action} holds"));
            }
            _ => {}
        }
        match permitted {
            Truth::True | Truth::Pending => None,
            Truth::Unknown => reason(format!(
                "a permission of {action} could not be checked: {}",
                unmeasured.join(", ")
            )),
            Truth::False if denied_by.is_empty() => {
                reason(format!("no permission covers {action}"))
            }
            Truth::False => reason(format!(
                "{action} is not permitted: {}",
                denied_by.join("; ")
            )),
        }
    }

    /// Any rule covering the action that holds; false if none covers it.
    async fn rules(&mut self, rules: &[CompiledRule]) -> Truth {
        let mut truth = Truth::False;
        for rule in rules {
            if self
                .extensions
                .includes(rule.action(), &self.request.action)
            {
                truth = truth.or(self.constraint(rule.constraint()).await);
            }
        }
        truth
    }

    async fn constraint(&mut self, constraint: &CompiledConstraint) -> Truth {
        match constraint {
            CompiledConstraint::And(items) => {
                let mut truth = Truth::True;
                for item in items {
                    truth = truth.and(Box::pin(self.constraint(item)).await);
                }
                truth
            }
            CompiledConstraint::Or(items) => {
                let mut truth = Truth::False;
                for item in items {
                    truth = truth.or(Box::pin(self.constraint(item)).await);
                }
                truth
            }
            CompiledConstraint::Xone(items) => {
                let mut truths = Vec::with_capacity(items.len());
                for item in items {
                    truths.push(Box::pin(self.constraint(item)).await);
                }
                Truth::exactly_one(&truths)
            }
            CompiledConstraint::Atomic {
                left_operand,
                operator,
                right_operand,
                measure,
            } => {
                let truth = match self.measure(left_operand, measure.as_ref()).await {
                    Measure::Pending => Truth::Pending,
                    Measure::Unknown => {
                        self.unmeasured.push(left_operand.clone());
                        Truth::Unknown
                    }
                    Measure::Value(value) => match self.extensions.operators.get(operator) {
                        Some(op) => match (&value, self.request.context.until()) {
                            // An instant judged ahead of the use holds if it holds over its span.
                            (Value::DateTime(_), Some(until)) => op
                                .compare(&value, right_operand)
                                .span(op.compare(&Value::DateTime(until), right_operand)),
                            _ => op.compare(&value, right_operand),
                        },
                        None => Truth::Unknown,
                    },
                };
                if truth == Truth::False {
                    self.failed
                        .push(format!("{left_operand} {operator} {right_operand}"));
                }
                truth
            }
        }
    }

    async fn measure(&mut self, key: &str, piece: Option<&OperandPiece>) -> Measure {
        if let Some(known) = self.measured.get(key) {
            return match known {
                Measure::Value(v) => Measure::Value(v.clone()),
                Measure::Pending => Measure::Pending,
                Measure::Unknown => Measure::Unknown,
            };
        }
        let cx = &self.request.context;
        let measure = match piece.map(OperandPiece::piece) {
            None => Measure::Unknown,
            Some(piece) if !piece.needs().iter().all(|n| cx.has(*n)) => Measure::Pending,
            Some(piece) => match piece.value(cx).await {
                Ok(value) => Measure::Value(value),
                Err(_) => Measure::Unknown,
            },
        };
        let copy = match &measure {
            Measure::Value(v) => Measure::Value(v.clone()),
            Measure::Pending => Measure::Pending,
            Measure::Unknown => Measure::Unknown,
        };
        self.measured.insert(key.to_string(), copy);
        measure
    }

    /// The decision with what was measured.
    pub(crate) fn into_decision(self, effect: Effect, reasons: Vec<Reason>) -> Decision {
        let mut decision = match effect {
            Effect::Permit => Decision::permit(),
            Effect::Deny => Decision::deny(reasons),
        };
        let mut values = BTreeMap::new();
        for (key, measure) in self.measured {
            match measure {
                Measure::Value(v) => {
                    values.insert(key, v);
                }
                Measure::Pending => decision.pending.push(key),
                Measure::Unknown => decision.unknown.push(key),
            }
        }
        decision.values = values;
        decision.commitments = self
            .request
            .policies
            .iter()
            .flat_map(|p| p.commitments().iter().map(ToString::to_string))
            .collect();
        decision.pending.sort();
        decision.unknown.sort();
        decision
    }
}
