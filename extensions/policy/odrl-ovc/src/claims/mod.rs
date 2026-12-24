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

//! A claim constraint: the credential type, the path to the claim in it and what it is compared
//! with.

pub mod operand;
pub mod path;

use std::sync::Arc;

use policy_spi::entities::{Value, ValueKind};
use policy_spi::extensions::{FormConstraint, LeftOperandTrait, WrittenConstraint};
use policy_spi::odrl::{OdrlVocab, RightOperand};
use serde_json::json;

use crate::claims::operand::ClaimOperand;
use crate::claims::path::ClaimPath;

/// Reads the members the profile asks for.
pub(crate) struct ClaimConstraint;

impl ClaimConstraint {
    const LEFT: &'static str = "ovc:leftOperand";
    const SUBJECT_TYPE: &'static str = "ovc:credentialSubjectType";
    /// Operators that compare an order, for which a text is read as what it looks like.
    const ORDERED: [&'static str; 4] = ["odrl:lt", "odrl:lteq", "odrl:gt", "odrl:gteq"];

    /// Parses an expanded JSON-LD OVC statement and captures its serializable `spec`.
    pub(crate) fn read(written: &serde_json::Value) -> Result<FormConstraint, String> {
        let written = WrittenConstraint::new(written);
        written.only(&[
            Self::LEFT,
            Self::SUBJECT_TYPE,
            "odrl:operator",
            "odrl:rightOperand",
        ])?;
        let path = ClaimPath::parse(written.text(Self::LEFT)?)?;
        let subject_type = written.text(Self::SUBJECT_TYPE)?.to_string();
        let operator = OdrlVocab::key(written.text("odrl:operator")?);
        let right_operand = written.right_operand()?;
        let kind = Self::kind(&operator, &right_operand);
        // Persist the inferred `ValueKind` in `spec` so `bind` reconstructs the operand offline.
        let spec = json!({
            "subjectType": subject_type,
            "path": path.to_string(),
            "kind": kind,
        });
        Ok(FormConstraint {
            label: format!("{subject_type}:{path}"),
            operand: Arc::new(ClaimOperand::new(subject_type, path, kind)),
            spec,
            operator,
            right_operand,
        })
    }

    /// Rebuilds a [`ClaimOperand`] from the serialized `spec` stored in a `CompiledPolicy`.
    pub(crate) fn bind(spec: &serde_json::Value) -> Result<Arc<dyn LeftOperandTrait>, String> {
        let subject_type = spec
            .get("subjectType")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "missing subjectType in claim spec".to_string())?
            .to_string();
        let raw_path = spec
            .get("path")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "missing path in claim spec".to_string())?;
        let path = ClaimPath::parse(raw_path)?;
        let kind_val = spec
            .get("kind")
            .cloned()
            .ok_or_else(|| "missing kind in claim spec".to_string())?;
        let kind: ValueKind =
            serde_json::from_value(kind_val).map_err(|e| format!("bad claim kind: {e}"))?;
        Ok(Arc::new(ClaimOperand::new(subject_type, path, kind)))
    }

    /// A claim has no declared type: it is read as the value it is compared with.
    fn kind(operator: &str, right: &RightOperand) -> ValueKind {
        let (value, datatype) = match right {
            RightOperand::Iri(_) => return ValueKind::Concept,
            RightOperand::List(items) => {
                return items
                    .first()
                    .map_or(ValueKind::Text, |item| Self::kind(operator, item))
            }
            RightOperand::Literal { value, datatype } => (value, datatype.as_deref()),
        };
        match datatype.and_then(|t| t.rsplit(['#', ':', '/']).next()) {
            Some("date" | "dateTime") => return ValueKind::DateTime,
            Some("duration") => return ValueKind::Duration,
            Some("integer" | "decimal" | "double" | "float") => return ValueKind::Number,
            Some("boolean") => return ValueKind::Bool,
            _ => {}
        }
        if value.is_number() {
            return ValueKind::Number;
        }
        if value.is_boolean() {
            return ValueKind::Bool;
        }
        if !Self::ORDERED.contains(&operator) {
            return ValueKind::Text;
        }
        [ValueKind::Number, ValueKind::DateTime, ValueKind::Duration]
            .into_iter()
            .find(|kind| Value::parse(*kind, value).is_ok())
            .unwrap_or(ValueKind::Text)
    }
}
