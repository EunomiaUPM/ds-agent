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

//! The frozen policy tables, and the checks that cross them.

use std::sync::Arc;

use common::extensions::{DeclTrait, Finding, FindingCode, Freezer, Table};

use crate::compiled::MeasureSource;
use crate::entities::Vocabulary;
use crate::extensions::action::{ActionTrait, ACTIONS};
use crate::extensions::constraint_form::{ConstraintFormTrait, CONSTRAINT_FORMS};
use crate::extensions::left_operand::{LeftOperandTrait, LEFT_OPERANDS};
use crate::extensions::operator::{OperatorTrait, OPERATORS};
use crate::extensions::vocabulary::VOCABULARIES;

/// The policy pieces of the process; read-only after the boot.
pub struct PolicyExtensions {
    pub operators: Table<dyn OperatorTrait>,
    pub left_operands: Table<dyn LeftOperandTrait>,
    pub actions: Table<dyn ActionTrait>,
    pub constraint_forms: Table<dyn ConstraintFormTrait>,
    /// The core profile and those of the packages.
    pub vocabularies: Table<Vocabulary>,
}

impl PolicyExtensions {
    /// Freezes the linked lists; an action included in an unknown one is a finding.
    pub fn freeze(freezer: &mut Freezer) -> Self {
        Self::freeze_with(freezer, Vec::new())
    }

    /// Like \`freeze\`, plus left operands that come from no tag (gRPC services).
    pub fn freeze_with(
        freezer: &mut Freezer,
        remote: Vec<Box<dyn DeclTrait<dyn LeftOperandTrait>>>,
    ) -> Self {
        let frozen = Self {
            operators: freezer.table("policy.operator", OPERATORS.iter()),
            left_operands: freezer.table_with("policy.left_operand", LEFT_OPERANDS.iter(), remote),
            actions: freezer.table("policy.action", ACTIONS.iter()),
            constraint_forms: freezer.table("policy.constraint_form", CONSTRAINT_FORMS.iter()),
            vocabularies: freezer.table("policy.vocabulary", VOCABULARIES.iter()),
        };
        for entry in frozen.actions.iter() {
            if let Some(parent) = entry.piece.included_in() {
                if frozen.actions.get(parent).is_none() {
                    freezer.finding(Finding::error(
                        FindingCode::UnknownNeed,
                        "policy.action",
                        &entry.meta.key,
                        format!("included in {parent}, which no piece declares"),
                    ));
                }
            }
        }
        for (prefix, owner) in frozen.clashing_prefixes() {
            freezer.finding(Finding::error(
                FindingCode::DuplicateKey,
                "policy.vocabulary",
                &owner,
                format!("the prefix {prefix} already names another namespace"),
            ));
        }
        frozen
    }

    /// Prefixes two profiles give to different namespaces: their keys would be confused.
    fn clashing_prefixes(&self) -> Vec<(String, String)> {
        let mut seen: Vec<(&String, &String)> = Vec::new();
        let mut clashing = Vec::new();
        for entry in self.vocabularies.iter() {
            for (prefix, namespace) in entry.piece.namespaces() {
                if seen.iter().any(|(p, n)| *p == prefix && *n != namespace) {
                    clashing.push((prefix.clone(), entry.meta.key.clone()));
                }
                seen.push((prefix, namespace));
            }
        }
        clashing
    }

    /// The vocabulary of the image: the core terms and those of every package.
    pub fn vocabulary(&self) -> Vocabulary {
        let core = Vocabulary::core();
        self.vocabularies
            .iter()
            .filter(|entry| entry.piece.version() != core.version())
            .fold(core.clone(), |all, entry| all.with(&entry.piece))
    }

    /// Whether a rule over `granted` covers the action `asked`: the same or included in it.
    pub fn includes(&self, granted: &str, asked: &str) -> bool {
        let mut current = Some(asked);
        // The chain is short; the bound only guards against a cycle.
        for _ in 0..16 {
            match current {
                Some(action) if action == granted => return true,
                Some(action) => {
                    current = self.actions.get(action).and_then(|a| a.included_in());
                }
                None => return false,
            }
        }
        false
    }

    /// Resolves the [`LeftOperandTrait`] PIP backing a serialized [`MeasureSource`].
    pub fn resolve_measure(&self, source: &MeasureSource) -> Option<Arc<dyn LeftOperandTrait>> {
        match source {
            MeasureSource::Operand { key } => self.left_operands.get(key).cloned(),
            MeasureSource::Form { form, spec } => self
                .constraint_forms
                .get(form)
                .and_then(|f| f.bind(spec).ok()),
        }
    }
}
