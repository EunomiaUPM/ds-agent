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

use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::TimeDelta;
use common_access::facades::catalog::Capability;
use common_extensions::Modality;
use common_validation::{Violation, Violations};

use crate::compiled::coherence::Coherence;
use crate::compiled::governance::CompiledGovernance;
use crate::compiled::policy::{
    Commitment, CommitmentKind, CompiledConstraint, CompiledPolicy, CompiledRule, MeasureSource,
    DEFAULT_POLICY_ENGINE_ID,
};
use crate::entities::codes::PolicyCodes;
use crate::entities::{
    CompiledPolicyGroup, ContextPart, PolicyFamily, PolicyPhase, Value, ValueKind, ValueKinds,
    Vocabulary,
};
use crate::extensions::{LeftOperandTrait, PolicyExtensions};
use crate::odrl::{
    ConflictStrategy, OdrlConstraint, OdrlPolicy, OdrlRule, PolicyKind, RightOperand, Vocab,
};
use crate::services::vocabulary::VocabularySourceTrait;

/// What a rule is for: deciding, or telling a commitment nothing checks.
#[derive(Clone, Copy)]
enum Standing<'a> {
    Decided {
        action: &'a str,
        family: PolicyFamily,
    },
    Committed,
}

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
    /// Vocabularies that only describe: what they say of a policy narrows nothing.
    const ANNOTATIONS: [&'static str; 7] = [
        "http://purl.org/dc/terms/",
        "http://purl.org/dc/elements/1.1/",
        "http://www.w3.org/2000/01/rdf-schema#",
        "http://www.w3.org/2004/02/skos/core#",
        "http://schema.org/",
        "https://schema.org/",
        "https://w3id.org/dspace/",
    ];
    /// Members the agents keep beside the rules, which no context defines.
    const NOTES: [&'static str; 2] = ["description", "timestamp"];

    pub fn new(
        extensions: Arc<PolicyExtensions>,
        vocabulary: Arc<dyn VocabularySourceTrait>,
    ) -> Self {
        Self {
            extensions,
            vocabulary,
            max_duration: None,
            unknown: vec![
                ContextPart::Credentials,
                ContextPart::Claims,
                ContextPart::Dataspace,
            ],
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
        Self::statements(policy, &mut found);
        let vocabulary = self.vocabulary.current();
        let family = PolicyFamily::Contract;
        let permissions = self.rules(&policy.permissions, family, &vocabulary, &mut found);
        let mut prohibitions = Vec::new();
        let mut commitments = Vec::new();
        for (i, rule) in policy.prohibitions.iter().enumerate() {
            let path = format!("prohibition[{i}]");
            if self.declares(rule, &vocabulary) {
                commitments.extend(self.commitment(rule, &path, &vocabulary, &mut found).map(
                    |rule| Commitment {
                        kind: CommitmentKind::Prohibition,
                        rule,
                    },
                ));
            } else {
                prohibitions.extend(self.decided(rule, &path, family, &vocabulary, &mut found));
            }
        }
        for (i, rule) in policy.obligations.iter().enumerate() {
            let path = format!("obligation[{i}]");
            let committed = self.commitment(rule, &path, &vocabulary, &mut found);
            if committed.is_some() && !self.declares(rule, &vocabulary) {
                found.push(Violation::new(
                    path,
                    PolicyCodes::POLICY_UNSUPPORTED,
                    "nothing here checks an obligation: it needs a term its profile declares as \
                     such, or its signer would believe it is checked",
                ));
                continue;
            }
            commitments.extend(committed.map(|rule| Commitment {
                kind: CommitmentKind::Obligation,
                rule,
            }));
        }
        if !found.is_empty() {
            return Err(found);
        }
        let (required_parts, state_keys, per_access) =
            self.inspect_rules(&permissions, &prohibitions);
        let usage_limit = CompiledPolicy::compute_usage_limit(&permissions);
        let compiled = CompiledPolicy {
            id: policy.id.clone().unwrap_or_default(),
            engine: DEFAULT_POLICY_ENGINE_ID.to_string(),
            kind: policy.kind,
            conflict: policy.conflict.unwrap_or(ConflictStrategy::Invalid),
            per_access,
            required_parts,
            state_keys,
            usage_limit,
            fixed_valid_until: None,
            custom_payload: None,
            permissions,
            prohibitions,
            commitments,
        };
        self.coherent(&compiled)?;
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

    /// Extracts required context parts, runtime state keys, and whether data access must decide.
    fn inspect_rules(
        &self,
        permissions: &[CompiledRule],
        prohibitions: &[CompiledRule],
    ) -> (Vec<ContextPart>, Vec<String>, bool) {
        let start = PolicyPhase::TransferStart.action();
        let mut measures = Vec::new();
        for rule in permissions.iter().chain(prohibitions) {
            rule.constraint.measures(&mut measures);
        }
        let mut parts = BTreeSet::new();
        let mut state_keys = BTreeSet::new();
        let mut has_remote = false;
        for (label, source) in measures {
            if label == Vocab::COUNT {
                state_keys.insert(CompiledPolicyGroup::USES_STATE_KEY.to_string());
            }
            if let MeasureSource::Operand { key } = source {
                has_remote |= self
                    .extensions
                    .left_operands
                    .entry(key)
                    .is_some_and(|e| e.meta.modality != Modality::Native);
            }
            if let Some(piece) = self.extensions.resolve_measure(source) {
                parts.extend(piece.needs().iter().copied());
            }
        }
        let per_access = parts.contains(&ContextPart::Usage)
            || has_remote
            || prohibitions
                .iter()
                .any(|r| !self.extensions.includes(&r.action, start));
        (
            parts.into_iter().collect(),
            state_keys.into_iter().collect(),
            per_access,
        )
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
        Self::statements(policy, &mut found);
        for (what, rules) in [
            ("prohibition", &policy.prohibitions),
            ("obligation", &policy.obligations),
        ] {
            if !rules.is_empty() {
                found.push(Violation::new(
                    what,
                    PolicyCodes::POLICY_UNSUPPORTED,
                    "governance only grants: write whom a capability is granted to",
                ));
            }
        }
        let vocabulary = self.vocabulary.current();
        let permissions = self.rules(
            &policy.permissions,
            PolicyFamily::Governance,
            &vocabulary,
            &mut found,
        );
        if !found.is_empty() {
            return Err(found);
        }
        let (required_parts, state_keys, _) = self.inspect_rules(&permissions, &[]);
        let rules = CompiledPolicy {
            id: policy.id.clone().unwrap_or_default(),
            engine: DEFAULT_POLICY_ENGINE_ID.to_string(),
            kind: PolicyKind::Set,
            conflict: ConflictStrategy::Invalid,
            per_access: false,
            required_parts,
            state_keys,
            usage_limit: None,
            fixed_valid_until: None,
            custom_payload: None,
            permissions,
            prohibitions: Vec::new(),
            commitments: Vec::new(),
        };
        self.coherent(&rules)?;
        Ok(CompiledGovernance {
            resource: resource.to_string(),
            rules: Arc::new(rules),
        })
    }

    /// Rules that cannot hold and offers that open more than one window.
    fn coherent(&self, policy: &CompiledPolicy) -> Result<(), Violations> {
        let mut found = Violations::new();
        let rules = [
            ("permission", &policy.permissions),
            ("prohibition", &policy.prohibitions),
        ];
        for (what, list) in rules {
            for (i, rule) in list.iter().enumerate() {
                for left in Coherence::contradictions(rule, &self.extensions) {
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

    /// What the policy says as a whole, outside its rules: it could narrow all of them, so only
    /// annotations pass.
    fn statements(policy: &OdrlPolicy, found: &mut Violations) {
        for term in &policy.unsupported {
            found.push(Self::unsupported("policy", term));
        }
        let narrowing = policy
            .extra
            .keys()
            .filter(|p| !Self::ANNOTATIONS.iter().any(|ns| p.starts_with(ns)))
            .filter(|p| !Self::NOTES.contains(&Vocab::key(p).as_str()));
        for predicate in narrowing {
            found.push(Self::unsupported("policy", predicate));
        }
    }

    /// Permissions, each one a rule that decides.
    fn rules(
        &self,
        rules: &[OdrlRule],
        family: PolicyFamily,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> Vec<CompiledRule> {
        rules
            .iter()
            .enumerate()
            .filter_map(|(i, rule)| {
                self.decided(rule, &format!("permission[{i}]"), family, vocabulary, found)
            })
            .collect()
    }

    /// Whether the rule names a term its profile says nothing checks: all of it is a commitment.
    fn declares(&self, rule: &OdrlRule, vocabulary: &Vocabulary) -> bool {
        let mut operands = Vec::new();
        for constraint in rule.constraints.iter().chain(&rule.refinements) {
            constraint.left_operands(&mut operands);
        }
        self.declarative_action(&Vocab::key(&rule.action), vocabulary)
            || operands
                .iter()
                .any(|left| self.declarative_operand(&Vocab::key(left), vocabulary))
    }

    /// A piece in the image makes a term checked, whatever its profile says.
    fn declarative_action(&self, key: &str, vocabulary: &Vocabulary) -> bool {
        vocabulary.is_declarative(key) && self.extensions.actions.get(key).is_none()
    }

    fn declarative_operand(&self, key: &str, vocabulary: &Vocabulary) -> bool {
        vocabulary.is_declarative(key) && self.extensions.left_operands.get(key).is_none()
    }

    /// A rule a decision depends on: its action and every term of it need their piece.
    fn decided(
        &self,
        rule: &OdrlRule,
        path: &str,
        family: PolicyFamily,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> Option<CompiledRule> {
        let action = self.admitted_action(rule, path, vocabulary, found)?;
        let at = format!("{path}.action");
        if self.declarative_action(&action, vocabulary) {
            found.push(Self::declarative(&at, &action));
            return None;
        }
        let Some(piece) = self.extensions.actions.get(&action) else {
            found.push(Self::not_covered(&at, "action", &action));
            return None;
        };
        if piece.family() != family {
            found.push(Self::wrong_family(&at, &action, piece.family(), family));
            return None;
        }
        let standing = Standing::Decided {
            action: &action,
            family,
        };
        let constraint = self.conditions(rule, path, standing, vocabulary, found);
        Some(CompiledRule { action, constraint })
    }

    /// A rule nothing checks; its terms are still of the vocabulary and well written.
    fn commitment(
        &self,
        rule: &OdrlRule,
        path: &str,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> Option<CompiledRule> {
        let action = self.admitted_action(rule, path, vocabulary, found)?;
        if let Some(piece) = self.extensions.actions.get(&action) {
            if piece.family() != PolicyFamily::Contract {
                let at = format!("{path}.action");
                let family = PolicyFamily::Contract;
                found.push(Self::wrong_family(&at, &action, piece.family(), family));
                return None;
            }
        }
        let constraint = self.conditions(rule, path, Standing::Committed, vocabulary, found);
        Some(CompiledRule { action, constraint })
    }

    fn admitted_action(
        &self,
        rule: &OdrlRule,
        path: &str,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> Option<String> {
        for term in &rule.unsupported {
            found.push(Self::unsupported(path, term));
        }
        let action = Vocab::key(&rule.action);
        if vocabulary.admits_action(&action) {
            return Some(action);
        }
        found.push(Self::not_in_vocabulary(
            &format!("{path}.action"),
            "action",
            &action,
        ));
        None
    }

    /// Every condition of the rule, all of which have to hold: its constraints, the refinements
    /// of its action and what other vocabularies write on it.
    fn conditions(
        &self,
        rule: &OdrlRule,
        path: &str,
        standing: Standing,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> CompiledConstraint {
        let constraints = rule
            .constraints
            .iter()
            .enumerate()
            .map(|(j, c)| (format!("{path}.constraint[{j}]"), c));
        let refinements = rule
            .refinements
            .iter()
            .enumerate()
            .map(|(j, c)| (format!("{path}.action.refinement[{j}]"), c));
        let mut compiled: Vec<CompiledConstraint> = constraints
            .chain(refinements)
            .filter_map(|(path, c)| self.constraint(c, standing, &path, vocabulary, found))
            .collect();
        for (predicate, written) in &rule.extra {
            let key = Vocab::key(predicate);
            let Some(form) = self.extensions.constraint_forms.get(&key) else {
                found.push(Self::unsupported(path, predicate));
                continue;
            };
            for (j, one) in written.iter().enumerate() {
                let path = format!("{path}.{key}[{j}]");
                match form.read(one) {
                    Ok(read) => compiled.extend(self.atomic(
                        &path,
                        standing,
                        (&read.label, &read.operand),
                        MeasureSource::Form {
                            form: key.clone(),
                            spec: read.spec,
                        },
                        &read.operator,
                        &read.right_operand,
                        found,
                    )),
                    Err(why) => {
                        found.push(Violation::new(path, PolicyCodes::POLICY_MALFORMED, why))
                    }
                }
            }
        }
        CompiledConstraint::And(compiled)
    }

    fn constraint(
        &self,
        constraint: &OdrlConstraint,
        standing: Standing,
        path: &str,
        vocabulary: &Vocabulary,
        found: &mut Violations,
    ) -> Option<CompiledConstraint> {
        let (left_iri, operator, right, unsupported) = match constraint {
            OdrlConstraint::And(items)
            | OdrlConstraint::Or(items)
            | OdrlConstraint::Xone(items) => {
                let compiled: Vec<CompiledConstraint> = items
                    .iter()
                    .enumerate()
                    .filter_map(|(i, c)| {
                        let path = format!("{path}[{i}]");
                        self.constraint(c, standing, &path, vocabulary, found)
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
        if !vocabulary.admits_left_operand(&left_key) {
            found.push(Self::not_in_vocabulary(path, "left operand", &left_key));
            return None;
        }
        if let Some(left) = self.extensions.left_operands.get(&left_key) {
            return self.atomic(
                path,
                standing,
                (&left_key, left),
                MeasureSource::Operand {
                    key: left_key.clone(),
                },
                operator,
                right,
                found,
            );
        }
        if !vocabulary.is_declarative(&left_key) {
            found.push(Self::not_covered(path, "left operand", &left_key));
            return None;
        }
        if let Standing::Decided { .. } = standing {
            found.push(Self::declarative(path, &left_key));
            return None;
        }
        let operator = Vocab::key(operator);
        let term = vocabulary.term(&left_key)?;
        if !term.takes(&operator) {
            found.push(Violation::new(
                path.to_string(),
                PolicyCodes::POLICY_OPERATOR_NOT_FOR_TYPE,
                format!("{left_key} is not compared with {operator}"),
            ));
            return None;
        }
        let kind = term.value_kind.unwrap_or_else(|| Self::kind_of(right));
        let right_operand = self.compared(path, &left_key, kind, &operator, right, found)?;
        Some(CompiledConstraint::Atomic {
            left_operand: left_key,
            operator,
            right_operand,
            measure: None,
        })
    }

    /// A comparison with what a piece measures; in a rule that decides, the piece has to be
    /// known where it is decided.
    #[allow(clippy::too_many_arguments)]
    fn atomic(
        &self,
        path: &str,
        standing: Standing,
        (label, operand): (&str, &Arc<dyn LeftOperandTrait>),
        source: MeasureSource,
        operator: &str,
        right: &RightOperand,
        found: &mut Violations,
    ) -> Option<CompiledConstraint> {
        let operator = Vocab::key(operator);
        let right_operand = self.compared(path, label, operand.kind(), &operator, right, found)?;
        if let Standing::Decided { action, family } = standing {
            if !self.placeable(action, family, operand.needs()) {
                found.push(Violation::new(
                    path.to_string(),
                    PolicyCodes::POLICY_OPERAND_NOT_PLACEABLE,
                    format!("{label} is not known where {action} is decided"),
                ));
                return None;
            }
            if let Some(part) = operand.needs().iter().find(|n| self.unknown.contains(n)) {
                let why = part.pending_reason().unwrap_or("nothing here fills it");
                found.push(Violation::new(
                    path.to_string(),
                    PolicyCodes::POLICY_OPERAND_UNAVAILABLE,
                    format!("{label} cannot be known in this connector: {why}"),
                ));
                return None;
            }
        }
        Some(CompiledConstraint::Atomic {
            left_operand: label.to_string(),
            operator,
            right_operand,
            measure: matches!(standing, Standing::Decided { .. }).then_some(source),
        })
    }

    /// The right operand read as `kind`, if the operator compares it.
    fn compared(
        &self,
        path: &str,
        left: &str,
        kind: ValueKind,
        operator: &str,
        right: &RightOperand,
        found: &mut Violations,
    ) -> Option<Value> {
        let Some(piece) = self.extensions.operators.get(operator) else {
            found.push(Self::not_covered(path, "operator", operator));
            return None;
        };
        if !piece.accepts().contains(kind) {
            found.push(Violation::new(
                path.to_string(),
                PolicyCodes::POLICY_OPERATOR_NOT_FOR_TYPE,
                format!("{operator} is not for {kind:?}"),
            ));
            return None;
        }
        Self::read_right(kind, right)
            .map_err(|reason| {
                found.push(Violation::new(
                    path.to_string(),
                    PolicyCodes::POLICY_BAD_RIGHT_OPERAND,
                    format!("{reason} (a {kind:?} for {left})"),
                ));
            })
            .ok()
    }

    /// The kind a right operand is written as, for a term whose profile does not say it.
    fn kind_of(right: &RightOperand) -> ValueKind {
        match right {
            RightOperand::Iri(_) => ValueKind::Concept,
            RightOperand::List(items) => items.first().map_or(ValueKind::Text, Self::kind_of),
            RightOperand::Literal { value, .. } if value.is_number() => ValueKind::Number,
            RightOperand::Literal { value, .. } if value.is_boolean() => ValueKind::Bool,
            RightOperand::Literal { .. } => ValueKind::Text,
        }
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
    fn read_right(kind: ValueKind, right: &RightOperand) -> Result<Value, String> {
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

    fn declarative(path: &str, key: &str) -> Violation {
        Violation::new(
            path.to_string(),
            PolicyCodes::POLICY_TERM_DECLARATIVE,
            format!(
                "nothing checks {key}, so no decision can depend on it: write it as an \
                 obligation or a prohibition of an offer"
            ),
        )
    }

    fn wrong_family(path: &str, action: &str, is: PolicyFamily, here: PolicyFamily) -> Violation {
        Violation::new(
            path.to_string(),
            PolicyCodes::POLICY_WRONG_FAMILY,
            format!(
                "{action} is a {} action; a {} policy cannot use it",
                is.name(),
                here.name()
            ),
        )
    }

    fn unsupported(path: &str, term: &str) -> Violation {
        let key = Vocab::key(term);
        let why = if key.starts_with("odrl:") {
            format!("{key} is outside the admitted ODRL subset")
        } else {
            format!("nothing here understands {key}, and it could limit what the policy allows")
        };
        Violation::new(path.to_string(), PolicyCodes::POLICY_UNSUPPORTED, why)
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
