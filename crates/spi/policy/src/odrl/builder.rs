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

//! Policies built in code, for tests and generators; in production they arrive as JSON-LD.

use serde_json::Value;

use crate::odrl::model::{OdrlConstraint, OdrlPolicy, OdrlRule, PolicyKind, RightOperand};
use crate::odrl::vocab::OdrlVocab;

impl OdrlPolicy {
    /// An agreement between two parties over `target`.
    pub fn agreement(id: &str, target: &str, assigner: &str, assignee: &str) -> Self {
        let mut policy = Self::new(PolicyKind::Agreement);
        policy.id = Some(id.to_string());
        policy.target = Some(target.to_string());
        policy.assigner = Some(assigner.to_string());
        policy.assignee = Some(assignee.to_string());
        policy
    }

    /// Adds a permission of `action` (a key such as `odrl:use`) under `constraints`.
    pub fn permit(mut self, action: &str, constraints: Vec<OdrlConstraint>) -> Self {
        self.permissions.push(OdrlRule::with(action, constraints));
        self
    }

    /// Adds a prohibition of `action` under `constraints`.
    pub fn prohibit(mut self, action: &str, constraints: Vec<OdrlConstraint>) -> Self {
        self.prohibitions.push(OdrlRule::with(action, constraints));
        self
    }

    /// Adds an obligation of `action` under `constraints`.
    pub fn oblige(mut self, action: &str, constraints: Vec<OdrlConstraint>) -> Self {
        self.obligations.push(OdrlRule::with(action, constraints));
        self
    }
}

impl OdrlRule {
    fn with(action: &str, constraints: Vec<OdrlConstraint>) -> Self {
        let mut rule = Self::new(OdrlVocab::iri(action));
        rule.constraints = constraints;
        rule
    }
}

impl OdrlConstraint {
    /// `left operator right` with keys such as `odrl:dateTime` and `odrl:lt`.
    pub fn atomic(left: &str, operator: &str, right: impl Into<Value>) -> Self {
        Self::Atomic {
            left_operand: OdrlVocab::iri(left),
            operator: OdrlVocab::iri(operator),
            right_operand: RightOperand::Literal {
                value: right.into(),
                datatype: None,
            },
            unsupported: Vec::new(),
        }
    }
}
