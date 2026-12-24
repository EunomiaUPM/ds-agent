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

//! `policy.constraint_form`: constraints another vocabulary writes with a statement of its own,
//! such as `ovc:constraint`. The form reads them; operators, kinds and phases work as always.

use std::sync::Arc;

use common_extensions::linkme::distributed_slice;
use common_extensions::NativeDecl;
use serde_json::Value;

use crate::extensions::LeftOperandTrait;
use crate::odrl::{OdrlReader, OdrlVocab, RightOperand};

/// A constraint a form has read: what it measures and what it is compared with.
pub struct FormConstraint {
    /// Names the measure in reasons and decisions; two constraints with it measure the same.
    pub label: String,
    pub operand: Arc<dyn LeftOperandTrait>,
    /// Serializable parameters stored in compiled plans so `bind` can reconstruct `operand`.
    pub spec: Value,
    /// The operator, as a key or an IRI.
    pub operator: String,
    pub right_operand: RightOperand,
}

/// Registered by the key of its statement; tag its impl with `#[constraint_form("ovc:constraint")]`.
pub trait ConstraintFormTrait: Send + Sync {
    /// Reads one value of the statement, as expanded JSON-LD; the error says what is wrong.
    fn read(&self, written: &Value) -> Result<FormConstraint, String>;

    /// Reconstructs the left operand from the serialized `spec` of a persisted compiled plan.
    fn bind(&self, spec: &Value) -> Result<Arc<dyn LeftOperandTrait>, String>;
}

/// A written constraint read by key, whatever prefix or IRI its document uses.
pub struct WrittenConstraint<'a>(&'a Value);

impl<'a> WrittenConstraint<'a> {
    pub fn new(written: &'a Value) -> Self {
        Self(written)
    }

    fn values(&self, key: &str) -> &'a [Value] {
        self.0
            .as_object()
            .into_iter()
            .flatten()
            .find(|(predicate, _)| OdrlVocab::key(predicate) == key)
            .and_then(|(_, values)| values.as_array())
            .map_or(&[], Vec::as_slice)
    }

    /// The text or the IRI of `key`.
    pub fn text(&self, key: &str) -> Result<&'a str, String> {
        self.values(key)
            .first()
            .and_then(|v| v.get("@value").or_else(|| v.get("@id")))
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{key} is missing"))
    }

    /// `odrl:rightOperand`, a list if it has several values.
    pub fn right_operand(&self) -> Result<RightOperand, String> {
        let mut read = self
            .values("odrl:rightOperand")
            .iter()
            .map(OdrlReader::right_operand)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        match read.len() {
            0 => Err("odrl:rightOperand is missing".into()),
            1 => Ok(read.remove(0)),
            _ => Ok(RightOperand::List(read)),
        }
    }

    /// Fails if it says anything besides `keys`: not understood, it could limit the policy.
    pub fn only(&self, keys: &[&str]) -> Result<(), String> {
        let unknown: Vec<String> = self
            .0
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(predicate, _)| !predicate.starts_with('@'))
            .map(|(predicate, _)| OdrlVocab::key(predicate))
            .filter(|key| !keys.contains(&key.as_str()))
            .collect();
        match unknown.is_empty() {
            true => Ok(()),
            false => Err(format!("nothing here understands {}", unknown.join(", "))),
        }
    }
}

pub type ConstraintFormDecl = NativeDecl<dyn ConstraintFormTrait>;

#[distributed_slice]
pub static CONSTRAINT_FORMS: [ConstraintFormDecl];
