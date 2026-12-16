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

//! What an ODRL document says, faithfully and unchecked; terms are full IRIs.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

/// `Set` (governance), `Offer` (a proposal) or `Agreement` (signed, immutable).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PolicyKind {
    Set,
    Offer,
    Agreement,
}

/// What happens when a permission and a prohibition both hold (ODRL `conflict`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictStrategy {
    Perm,
    Prohibit,
    Invalid,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OdrlPolicy {
    pub id: Option<String>,
    pub kind: PolicyKind,
    pub profiles: Vec<String>,
    pub target: Option<String>,
    pub assigner: Option<String>,
    pub assignee: Option<String>,
    pub conflict: Option<ConflictStrategy>,
    pub permissions: Vec<OdrlRule>,
    pub prohibitions: Vec<OdrlRule>,
    pub obligations: Vec<OdrlRule>,
    /// ODRL terms outside the subset, by IRI.
    pub unsupported: Vec<String>,
    /// Statements from other vocabularies, expanded, kept for the way back.
    pub extra: BTreeMap<String, Json>,
}

/// A permission, a prohibition or an obligation.
#[derive(Debug, Clone, PartialEq)]
pub struct OdrlRule {
    pub action: String,
    pub target: Option<String>,
    pub assigner: Option<String>,
    pub assignee: Option<String>,
    pub constraints: Vec<OdrlConstraint>,
    /// Constraints refining the action; they must hold together with \`constraints\`.
    pub refinements: Vec<OdrlConstraint>,
    pub unsupported: Vec<String>,
    /// Statements of other vocabularies on the rule or its assignee, such as `ovc:constraint`,
    /// expanded; the compiler reads those it has a form for and refuses the rest.
    pub extra: BTreeMap<String, Vec<Json>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OdrlConstraint {
    Atomic {
        left_operand: String,
        operator: String,
        right_operand: RightOperand,
        unsupported: Vec<String>,
    },
    And(Vec<OdrlConstraint>),
    Or(Vec<OdrlConstraint>),
    /// Exactly one of them holds.
    Xone(Vec<OdrlConstraint>),
}

/// The value written in the policy: a literal, an IRI or a list of them.
#[derive(Debug, Clone, PartialEq)]
pub enum RightOperand {
    Literal {
        value: Json,
        datatype: Option<String>,
    },
    Iri(String),
    List(Vec<RightOperand>),
}

impl OdrlPolicy {
    pub fn new(kind: PolicyKind) -> Self {
        Self {
            id: None,
            kind,
            profiles: Vec::new(),
            target: None,
            assigner: None,
            assignee: None,
            conflict: None,
            permissions: Vec::new(),
            prohibitions: Vec::new(),
            obligations: Vec::new(),
            unsupported: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}

impl OdrlConstraint {
    /// Every left operand it names.
    pub fn left_operands<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Self::Atomic { left_operand, .. } => out.push(left_operand),
            Self::And(items) | Self::Or(items) | Self::Xone(items) => {
                items.iter().for_each(|c| c.left_operands(out))
            }
        }
    }
}

impl OdrlRule {
    pub fn new(action: impl Into<String>) -> Self {
        Self {
            action: action.into(),
            target: None,
            assigner: None,
            assignee: None,
            constraints: Vec::new(),
            refinements: Vec::new(),
            unsupported: Vec::new(),
            extra: BTreeMap::new(),
        }
    }
}
