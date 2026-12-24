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

//! What the engine answers: always a decision, never an error.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::entities::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Effect {
    Permit,
    Deny,
}

/// Why a decision went the way it did, in words a peer or an auditor can read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reason {
    /// The policy it comes from.
    pub policy: String,
    pub message: String,
}

/// The effect, its reasons and what was measured to reach it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Decision {
    pub effect: Effect,
    pub reasons: Vec<Reason>,
    /// Each left operand measured, once per evaluation.
    pub values: BTreeMap<String, Value>,
    /// Left operands not measurable yet at this phase.
    pub pending: Vec<String>,
    /// Left operands whose measure failed.
    pub unknown: Vec<String>,
    /// What the policies ask and nothing checks, so nobody reads a permit as their keeping.
    pub commitments: Vec<String>,
}

impl Decision {
    pub fn permit() -> Self {
        Self::with(Effect::Permit, Vec::new())
    }

    pub fn deny(reasons: Vec<Reason>) -> Self {
        Self::with(Effect::Deny, reasons)
    }

    fn with(effect: Effect, reasons: Vec<Reason>) -> Self {
        Self {
            effect,
            reasons,
            values: BTreeMap::new(),
            pending: Vec::new(),
            unknown: Vec::new(),
            commitments: Vec::new(),
        }
    }

    pub fn is_permit(&self) -> bool {
        self.effect == Effect::Permit
    }
}
