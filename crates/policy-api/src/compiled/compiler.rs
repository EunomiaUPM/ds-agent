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

//! `OdrlPolicy` to `CompiledPolicy` (contracts) or `CompiledGovernance`: what can be stored is
//! decided here, so evaluation has no surprises. Every problem is reported at once, each with its
//! `POLICY_*` code.

use std::sync::Arc;

use chrono::TimeDelta;
use common::extensions::Modality;
use common::validation::{Violation, Violations};

use crate::compiled::coherence::Coherence;

use crate::compiled::governance::CompiledGovernance;
use crate::compiled::policy::{CompiledConstraint, CompiledPolicy, CompiledRule};
use crate::entities::codes::PolicyCodes;
use crate::entities::{
    Capability, ContextPart, PolicyFamily, PolicyPhase, Value, ValueKinds, Vocabulary,
};
use crate::extensions::PolicyExtensions;
use crate::odrl::{
    ConflictStrategy, OdrlConstraint, OdrlPolicy, OdrlRule, PolicyKind, RightOperand, Vocab,
};
use crate::services::vocabulary::VocabularySourceTrait;

/// Compiles against the frozen tables and the vocabulary in force.
#[derive(Clone)]
pub struct PolicyCompiler {
    extensions: Arc<PolicyExtensions>,
    vocabulary: Arc<dyn VocabularySourceTrait>,
    /// The longest an agreement may hold; an offer asking for more is refused.
    max_duration: Option<TimeDelta>,
    /// Context parts this connector cannot fill yet; a term that reads one is refused.
    unknown: Vec<ContextPart>,
}

impl PolicyCompiler {
    pub fn new(
        extensions: Arc<PolicyExtensions>,
        vocabulary: Arc<dyn VocabularySourceTrait>,
    ) -> Self {
        Self {
            extensions,
            vocabulary,
            max_duration: None,
            unknown: vec![ContextPart::Credentials, ContextPart::Dataspace],
        }
    }

    /// The connector fills `part` from now on, such as credentials once a source is wired.
    pub fn knowing(mut self, part: ContextPart) -> Self {
        self.unknown.retain(|p| *p != part);
        self
    }

    pub fn with_max_duration(mut self, max: TimeDelta) -> Self {
        self.max_duration = Some(max);
        self
    }

    /// The version of the vocabulary new policies compile against, as agreements record it.
    pub fn vocabulary_version(&self) -> String {
        self.vocabulary.current().version().to_string()
    }

    /// A contract (offer or agreement) compiled, or every violation found.
    pub fn compile(&self, policy: &OdrlPolicy) -> Result<CompiledPolicy, Violations> {
        self.read_contract(policy).map_err(PolicyCodes::named)
    }

    fn read_contract(&self, policy: &OdrlPolicy) -> Result<CompiledPolicy, Violations> {
        let mut found = Violations::new();
        if let Some(why) = Coherence::too_large(policy) {
            found.push(Violation::new("policy", PolicyCodes::POLICY_TOO_LARGE, why));
            return Err(found);
        }
        if policy.kind == PolicyKind::Set {
            found.push(Violation::new(
                "@type",
                PolicyCodes::POLICY_WRONG_FAMILY,
                "a Set is governance: store it as the governance of its resource",
            ));
            return Err(found);
        }
        for term in &policy.unsupported {
            found.push(Self::unsupported("policy", term));
        }
        let vocabulary = self.vocabulary.current();
        let family = PolicyFamily::Contract;
        let permissions = self.rules(
            &policy.permissions,
            "permission",
            family,
            &vocabulary,
            &mut found,
        );
        let prohibitions = self.rules(
            &policy.prohibitions,
            "prohibition",
            family,
            &vocabulary,
            &mut found,
        );
        if !found.is_empty() {
            return Err(found);
        }
        let compiled = CompiledPolicy {
            id: policy.id.clone().unwrap_or_default(),
            kind: policy.kind,
            conflict: policy.conflict.unwrap_or(ConflictStrategy::Invalid),
            per_access: self.per_access(&permissions, &prohibitions),
            permissions,
            prohibitions,
        };
        self.coherent(&compiled)?;
        self.local_in_data_access(&compiled)?;
        self.within_the_maximum(&compiled)?;
        self.warn_conflicts(&compiled);
        Ok(compiled)
    }

    /// Only offers are refused: an agreement already signed still has to compile.
    fn within_the_maximum(&self, policy: &CompiledPolicy) -> Result<(), Violations> {
        let Some(max) = self
            .max_duration
            .filter(|_| policy.kind == PolicyKind::Offer)
        else {
            return Ok(());
        };
        let mut found = Violations::new();
        for duration in Coherence::beyond(policy, max) {
            found.push(Violation::new(
                "policy",
                PolicyCodes::POLICY_EXCEEDS_CONNECTOR_LIMIT,
                format!(
                    "{} days exceed the connector maximum of {} days",
                    duration.num_days(),
                    max.num_days()
                ),
            ));
        }
        if found.is_empty() {
            Ok(())
        } else {
            Err(found)
        }
    }

    /// An operand only the data request knows, or a prohibition no transfer start sees.
    fn per_access(&self, permissions: &[CompiledRule], prohibitions: &[CompiledRule]) -> bool {
        let start = PolicyPhase::TransferStart.action();
        let mut operands = Vec::new();
        for rule in permissions.iter().chain(prohibitions) {
            rule.constraint.left_operands(&mut operands);
        }
        let measured_there = operands.iter().any(|key| {
            self.extensions.left_operands.get(key).is_some_and(|o| {
                o.needs()
                    .iter()
                    .any(|n| matches!(n, ContextPart::Request | ContextPart::Usage))
            })
        });
        measured_there
            || prohibitions
                .iter()
                .any(|r| !self.extensions.includes(&r.action, start))
    }

    /// Offers and agreements are decided at the dataplane too, where no piece may call out.
    fn local_in_data_access(&self, policy: &CompiledPolicy) -> Result<(), Violations> {
        let mut operands = Vec::new();
        for rule in policy.permissions.iter().chain(&policy.prohibitions) {
            rule.constraint.left_operands(&mut operands);
        }
        operands.sort();
        operands.dedup();
        let mut found = Violations::new();
        for key in operands {
            let remote = self
                .extensions
                .left_operands
                .entry(key)
                .is_some_and(|e| e.meta.modality != Modality::Native);
            if remote {
                found.push(Violation::new(
                    "policy",
                    PolicyCodes::POLICY_REMOTE_IN_DATA_ACCESS,
                    format!(
                        "{key} is measured by another service, which the dataplane never calls"
                    ),
                ));
            }
        }
        if found.is_empty() {
            Ok(())
        } else {
            Err(found)
        }
    }

    /// The governance of `resource`: it only grants capabilities, so a prohibition or a contract
    /// action is refused, and its constraints may read only what governance knows.
    pub fn governance(
        &self,
        resource: &str,
        policy: &OdrlPolicy,
    ) -> Result<CompiledGovernance, Violations> {
        self.read_governance(resource, policy)
            .map_err(PolicyCodes::named)
    }

    fn read_governance(
        &self,
        resource: &str,
        policy: &OdrlPolicy,
    ) -> Result<CompiledGovernance, Violations> {
        let mut found = Violations::new();
        if let Some(why) = Coherence::too_large(policy) {
            found.push(Violation::new("policy", PolicyCodes::POLICY_TOO_LARGE, why));
            return Err(found);
        }
        for term in &policy.unsupported {
            found.push(Self::unsupported("policy", term));
        }
        if !policy.prohibitions.is_empty() {
            found.push(Violation::new(
                "prohibition",
                PolicyCodes::POLICY_UNSUPPORTED,
                "governance only grants: write whom a capability is granted to",
            ));
        }
        let vocabulary = self.vocabulary.current();
        let permissions = self.rules(
            &policy.permissions,
            "permission",
            PolicyFamily::Governance,
            &vocabulary,
            &mut found,
        );
        if !found.is_empty() {
            return Err(found);
        }
        let rules = CompiledPolicy {
            id: policy.id.clone().unwrap_or_default(),
            kind: PolicyKind::Set,
            conflict: ConflictStrategy::Invalid,
            per_access: false,
            permissions,
            prohibitions: Vec::new(),
        };
        self.coherent(&rules)?;
        Ok(CompiledGovernance {
            resource: resource.to_string(),
            rules: Arc::new(rules),
        })
    }

    /// Rules that cannot hold and offers that open more than one window.
    fn coherent(&self, policy: &CompiledPolicy) -> Result<(), Violations> {
        let sets = |key: &str| {
            self.extensions
                .left_operands
                .get(key)
                .is_some_and(|o| o.measures_set())
        };
        let mut found = Violations::new();
        let rules = [
            ("permission", &policy.permissions),
            ("prohibition", &policy.prohibitions),
        ];
        for (what, list) in rules {
            for (i, rule) in list.iter().enumerate() {
                for left in Coherence::contradictions(rule, &sets) {
                    found.push(Violation::new(
                        format!("{what}[{i}]"),
                        PolicyCodes::POLICY_CONTRADICTION,
                        format!("no value of {left} meets every constraint of this rule"),
                    ));
                }
            }
        }
        if Coherence::windows(policy) > 1 {
            found.push(Violation::new(
                "permission",
                PolicyCodes::POLICY_MULTIPLE_VALIDITY,
                "the permissions open different validity windows: publish one offer per window",
            ));
        }
        if found.is_empty() {
            Ok(())
        } else {
            Err(found)
        }
    }

    fn rules(
        &self,
        rules: &[OdrlRule],
        what: &str,
        family: PolicyFamily,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> Vec<CompiledRule> {
        let mut compiled = Vec::new();
        for (i, rule) in rules.iter().enumerate() {
            let path = format!("{what}[{i}]");
            for term in &rule.unsupported {
                found.push(Self::unsupported(&path, term));
            }
            let action = Vocab::key(&rule.action);
            if !vocabulary.admits_action(&action) {
                found.push(Self::not_in_vocabulary(
                    &format!("{path}.action"),
                    "action",
                    &action,
                ));
                continue;
            }
            let Some(piece) = self.extensions.actions.get(&action) else {
                found.push(Violation::new(
                    format!("{path}.action"),
                    PolicyCodes::POLICY_TERM_NOT_COVERED,
                    format!("this release cannot evaluate the action {action}"),
                ));
                continue;
            };
            if piece.family() != family {
                found.push(Violation::new(
                    format!("{path}.action"),
                    PolicyCodes::POLICY_WRONG_FAMILY,
                    format!(
                        "{action} is a {} action; a {} policy cannot use it",
                        piece.family().name(),
                        family.name()
                    ),
                ));
                continue;
            }
            // A refinement narrows the action: it must hold together with the rule's constraints.
            let refinements = rule
                .refinements
                .iter()
                .enumerate()
                .map(|(j, c)| (format!("{path}.action.refinement[{j}]"), c));
            let constraints: Vec<CompiledConstraint> = rule
                .constraints
                .iter()
                .enumerate()
                .map(|(j, c)| (format!("{path}.constraint[{j}]"), c))
                .chain(refinements)
                .filter_map(|(path, c)| {
                    self.constraint(c, &action, family, &path, vocabulary, found)
                })
                .collect();
            compiled.push(CompiledRule {
                action,
                constraint: CompiledConstraint::And(constraints),
            });
        }
        compiled
    }

    fn constraint(
        &self,
        constraint: &OdrlConstraint,
        action: &str,
        family: PolicyFamily,
        path: &str,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> Option<CompiledConstraint> {
        let (left_iri, operator_iri, right, unsupported) = match constraint {
            OdrlConstraint::And(items)
            | OdrlConstraint::Or(items)
            | OdrlConstraint::Xone(items) => {
                let compiled: Vec<CompiledConstraint> = items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, c)| {
                        let path = format!("{path}[{i}]");
                        self.constraint(c, action, family, &path, vocabulary, found)
                    })
                    .collect();
                return Some(match constraint {
                    OdrlConstraint::And(_) => CompiledConstraint::And(compiled),
                    OdrlConstraint::Xone(_) => CompiledConstraint::Xone(compiled),
                    _ => CompiledConstraint::Or(compiled),
                });
            }
            OdrlConstraint::Atomic {
                left_operand,
                operator,
                right_operand,
                unsupported,
            } => (left_operand, operator, right_operand, unsupported),
        };
        for term in unsupported {
            found.push(Self::unsupported(path, term));
        }
        let left_key = Vocab::key(left_iri);
        let operator_key = Vocab::key(operator_iri);
        if !vocabulary.admits_left_operand(&left_key) {
            found.push(Self::not_in_vocabulary(path, "left operand", &left_key));
            return None;
        }
        let Some(left) = self.extensions.left_operands.get(&left_key) else {
            found.push(Self::not_covered(path, "left operand", &left_key));
            return None;
        };
        let Some(operator) = self.extensions.operators.get(&operator_key) else {
            found.push(Self::not_covered(path, "operator", &operator_key));
            return None;
        };
        let kind = left.kind();
        if !operator.accepts().contains(kind) {
            found.push(Violation::new(
                path.to_string(),
                PolicyCodes::POLICY_OPERATOR_NOT_FOR_TYPE,
                format!("{operator_key} is not for {kind:?}"),
            ));
            return None;
        }
        if !self.placeable(action, family, left.needs()) {
            found.push(Violation::new(
                path.to_string(),
                PolicyCodes::POLICY_OPERAND_NOT_PLACEABLE,
                format!("{left_key} is not known where {action} is decided"),
            ));
            return None;
        }
        if let Some(part) = left.needs().iter().find(|n| self.unknown.contains(n)) {
            let why = part.pending_reason().unwrap_or("nothing here fills it");
            found.push(Violation::new(
                path.to_string(),
                PolicyCodes::POLICY_OPERAND_UNAVAILABLE,
                format!("{left_key} cannot be known in this connector: {why}"),
            ));
            return None;
        }
        let right_operand = match Self::read_right(kind, right) {
            Ok(value) => value,
            Err(reason) => {
                found.push(Violation::new(
                    path.to_string(),
                    PolicyCodes::POLICY_BAD_RIGHT_OPERAND,
                    format!("{reason} (a {kind:?} for {left_key})"),
                ));
                return None;
            }
        };
        Some(CompiledConstraint::Atomic {
            left_operand: left_key,
            operator: operator_key,
            right_operand,
        })
    }

    /// Some phase that decides an action this rule covers knows every part the operand needs;
    /// governance is decided over its capability with what governance may read.
    fn placeable(&self, action: &str, family: PolicyFamily, needs: &[ContextPart]) -> bool {
        PolicyPhase::ALL.into_iter().any(|phase| match family {
            PolicyFamily::Contract => {
                self.extensions.includes(action, phase.action())
                    && needs.iter().all(|n| phase.provides().contains(n))
            }
            PolicyFamily::Governance => phase.capability().is_some_and(|c: Capability| {
                self.extensions.includes(action, c.key())
                    && needs
                        .iter()
                        .all(|n| phase.governance_provides().contains(n))
            }),
        })
    }

    /// A literal or IRI read as `kind`; a list item by item, for `isAnyOf` and `isNoneOf`.
    fn read_right(kind: crate::entities::ValueKind, right: &RightOperand) -> Result<Value, String> {
        match right {
            RightOperand::Literal { value, .. } => Value::parse(kind, value),
            RightOperand::Iri(iri) if ValueKinds::CONCEPT.contains(kind) => {
                Ok(Value::Concept(iri.clone()))
            }
            RightOperand::Iri(iri) => Err(format!("{iri} is an IRI")),
            RightOperand::List(items) => items
                .iter()
                .map(|item| Self::read_right(kind, item))
                .collect::<Result<_, _>>()
                .map(Value::List),
        }
    }

    /// A permission and a prohibition over the same action may clash; the strategy decides.
    fn warn_conflicts(&self, policy: &CompiledPolicy) {
        let clash = policy.permissions.iter().any(|p| {
            policy.prohibitions.iter().any(|q| {
                self.extensions.includes(&p.action, &q.action)
                    || self.extensions.includes(&q.action, &p.action)
            })
        });
        if clash {
            tracing::warn!(
                policy = policy.id,
                conflict = ?policy.conflict,
                "a permission and a prohibition share an action; the conflict strategy decides"
            );
        }
    }

    fn unsupported(path: &str, term: &str) -> Violation {
        Violation::new(
            path.to_string(),
            PolicyCodes::POLICY_UNSUPPORTED,
            format!("{} is outside the admitted ODRL subset", Vocab::key(term)),
        )
    }

    fn not_in_vocabulary(path: &str, what: &str, key: &str) -> Violation {
        Violation::new(
            path.to_string(),
            PolicyCodes::POLICY_TERM_NOT_IN_VOCABULARY,
            format!("the {what} {key} is not in the vocabulary in force"),
        )
    }

    fn not_covered(path: &str, what: &str, key: &str) -> Violation {
        Violation::new(
            path.to_string(),
            PolicyCodes::POLICY_TERM_NOT_COVERED,
            format!("this release cannot evaluate the {what} {key}"),
        )
    }
}
