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

//! Checkpoints and their rules as extension points: `checkpoint!` names a message of a flow,
//! `#[rule]` adds a validator to one stage of it, and the runner is built from the frozen tables.

use std::any::{Any, TypeId};
use std::sync::Arc;

use common_extensions::linkme::distributed_slice;
use common_extensions::{
    DeclMeta, DeclTrait, ExtensionContext, Finding, FindingCode, Freezer, Modality, Origin, Table,
};
use common_validation::{Stage, Validator};
use serde_json::{json, Value};
use ymir_core::errors::Outcome;

use crate::{DspMessage, FlowTrait};

/// A rule's validator, built once at freeze; its concrete type is checked against its checkpoint.
pub type BuiltRule = Arc<dyn Any + Send + Sync>;

/// Every `checkpoint!` of the image.
#[distributed_slice]
pub static CHECKPOINTS: [CheckpointDecl];

/// Every `#[rule]` of the image, and the ownership rule of each `owned` checkpoint.
#[distributed_slice]
pub static RULES: [RuleDecl];

/// What `checkpoint!` writes.
pub struct CheckpointDecl {
    pub name: &'static str,
    pub crate_name: &'static str,
    pub crate_version: &'static str,
    pub description: &'static str,
    pub flow: fn() -> TypeId,
    pub flow_name: fn() -> &'static str,
    /// Type of the validators Shape rules return, and its name.
    pub input: fn() -> (TypeId, &'static str),
    /// Type of the validators of the later stages, and its name.
    pub facts: fn() -> (TypeId, &'static str),
    /// `FlowTrait::HEARS_PEERS` of its flow.
    pub hears_peers: bool,
    pub key: fn() -> Box<dyn Any + Send + Sync>,
    /// The policy phase evaluated after the rules, if any.
    pub policy: Option<&'static str>,
}

impl CheckpointDecl {
    pub fn input_of<F: FlowTrait>() -> (TypeId, &'static str) {
        Self::validator_of::<F::Input>()
    }

    pub fn facts_of<F: FlowTrait>() -> (TypeId, &'static str) {
        Self::validator_of::<F::Facts>()
    }

    fn validator_of<S: 'static>() -> (TypeId, &'static str) {
        (TypeId::of::<Validator<S>>(), std::any::type_name::<S>())
    }
}

/// What a rule checks: what arrived, the loaded facts, the peer's answer to `send`, or the message
/// itself, for a package that knows no agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleOn {
    Input,
    Facts,
    Reply,
    Message,
}

/// What `#[rule]` writes.
pub struct RuleDecl {
    /// A checkpoint name, or `prefix.*` for every checkpoint below it.
    pub checkpoint: &'static str,
    pub name: &'static str,
    pub stage: Stage,
    pub on: RuleOn,
    pub crate_name: &'static str,
    pub crate_version: &'static str,
    pub replaces: bool,
    pub description: &'static str,
    /// The return type as written, for messages.
    pub subject: &'static str,
    pub build: fn() -> BuiltRule,
}

/// A frozen checkpoint.
pub struct Checkpoint {
    pub name: &'static str,
    pub flow: TypeId,
    pub flow_name: &'static str,
    pub input: (TypeId, &'static str),
    pub facts: (TypeId, &'static str),
    pub hears_peers: bool,
    pub key: Box<dyn Any + Send + Sync>,
    pub policy: Option<&'static str>,
}

/// A frozen rule.
pub struct CheckpointRule {
    pub checkpoint: &'static str,
    pub stage: Stage,
    pub on: RuleOn,
    pub subject: &'static str,
    pub validator: BuiltRule,
}

impl CheckpointRule {
    pub fn applies_to(&self, checkpoint: &str) -> bool {
        match self.checkpoint.strip_suffix(".*") {
            Some(prefix) => checkpoint
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('.')),
            None => self.checkpoint == checkpoint,
        }
    }

    /// The validator type this rule must return on `checkpoint`.
    fn expected(&self, checkpoint: &Checkpoint) -> (TypeId, &'static str) {
        match self.on {
            RuleOn::Input => checkpoint.input,
            RuleOn::Facts => checkpoint.facts,
            RuleOn::Reply => (
                TypeId::of::<Validator<Value>>(),
                std::any::type_name::<Value>(),
            ),
            RuleOn::Message => (
                TypeId::of::<Validator<DspMessage>>(),
                std::any::type_name::<DspMessage>(),
            ),
        }
    }
}

impl DeclTrait<Checkpoint> for CheckpointDecl {
    fn meta(&self) -> DeclMeta {
        DeclMeta {
            key: self.name.to_string(),
            crate_name: self.crate_name,
            crate_version: self.crate_version,
            modality: Modality::Native,
            replaces: false,
            description: self.description,
            details: json!({
                "flow": (self.flow_name)(),
                "policy": self.policy,
            }),
        }
    }

    fn build(&self, _cx: &ExtensionContext) -> Outcome<Arc<Checkpoint>> {
        Ok(Arc::new(Checkpoint {
            name: self.name,
            flow: (self.flow)(),
            flow_name: (self.flow_name)(),
            input: (self.input)(),
            facts: (self.facts)(),
            hears_peers: self.hears_peers,
            key: (self.key)(),
            policy: self.policy,
        }))
    }
}

impl DeclTrait<CheckpointRule> for RuleDecl {
    fn meta(&self) -> DeclMeta {
        DeclMeta {
            key: format!("{}#{}", self.checkpoint, self.name),
            crate_name: self.crate_name,
            crate_version: self.crate_version,
            modality: Modality::Native,
            replaces: self.replaces,
            description: self.description,
            details: json!({
                "checkpoint": self.checkpoint,
                "stage": self.stage.to_string(),
                "on": format!("{:?}", self.on).to_lowercase(),
            }),
        }
    }

    fn build(&self, _cx: &ExtensionContext) -> Outcome<Arc<CheckpointRule>> {
        Ok(Arc::new(CheckpointRule {
            checkpoint: self.checkpoint,
            stage: self.stage,
            on: self.on,
            subject: self.subject,
            validator: (self.build)(),
        }))
    }
}

/// The frozen checkpoints and rules of the process.
pub struct CheckpointExtensions {
    pub checkpoints: Table<Checkpoint>,
    pub rules: Table<CheckpointRule>,
}

impl CheckpointExtensions {
    /// Freezes the linked lists and checks every rule against the checkpoints it names.
    pub fn freeze(freezer: &mut Freezer) -> Self {
        Self::freeze_from(freezer, CHECKPOINTS.iter(), RULES.iter())
    }

    /// The same from given declarations; for tests.
    pub fn freeze_from<'a>(
        freezer: &mut Freezer,
        checkpoints: impl IntoIterator<Item = &'a CheckpointDecl>,
        rules: impl IntoIterator<Item = &'a RuleDecl>,
    ) -> Self {
        let frozen = Self {
            checkpoints: freezer.table("checkpoint", checkpoints),
            rules: freezer.table("checkpoint.rule", rules),
        };
        for finding in frozen.mismatches() {
            freezer.finding(finding);
        }
        frozen
    }

    /// The checkpoints of flow `F`.
    pub fn of_flow<F: FlowTrait>(&self) -> impl Iterator<Item = &Arc<Checkpoint>> {
        self.checkpoints
            .iter()
            .map(|e| &e.piece)
            .filter(|c| c.flow == TypeId::of::<F>())
    }

    /// The rules of one checkpoint, with whether each one comes from ds-agent itself.
    pub fn rules_of<'a>(
        &'a self,
        checkpoint: &'a str,
    ) -> impl Iterator<Item = (&'a CheckpointRule, &'a Origin)> + 'a {
        self.rules
            .iter()
            .filter(move |e| e.piece.applies_to(checkpoint))
            .map(|e| (e.piece.as_ref(), &e.meta.origin))
    }

    /// Rules on no checkpoint, and rules whose validator does not fit their stage.
    fn mismatches(&self) -> Vec<Finding> {
        let mut findings = Vec::new();
        for entry in self.rules.iter() {
            let rule = &entry.piece;
            let mut matched = false;
            for checkpoint in self.checkpoints.iter().map(|e| &e.piece) {
                if !rule.applies_to(checkpoint.name) {
                    continue;
                }
                matched = true;
                if rule.on == RuleOn::Message && !checkpoint.hears_peers {
                    findings.push(Finding::error(
                        FindingCode::RuleSubject,
                        "checkpoint.rule",
                        &entry.meta.key,
                        format!(
                            "{} hears no peer: a rule on its message would never run",
                            checkpoint.name
                        ),
                    ));
                    continue;
                }
                let (expected, name) = rule.expected(checkpoint);
                if (*rule.validator).type_id() != expected {
                    findings.push(Finding::error(
                        FindingCode::RuleSubject,
                        "checkpoint.rule",
                        &entry.meta.key,
                        format!(
                            "{} expects Validator<{name}> at {}, the rule returns {}",
                            checkpoint.name, rule.stage, rule.subject
                        ),
                    ));
                }
            }
            if !matched {
                findings.push(Finding::error(
                    FindingCode::UnknownCheckpoint,
                    "checkpoint.rule",
                    &entry.meta.key,
                    format!("no checkpoint is called {}", rule.checkpoint),
                ));
            }
        }
        findings
    }
}
