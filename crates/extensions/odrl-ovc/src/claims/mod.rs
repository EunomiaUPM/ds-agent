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

use policy_api::entities::{Value, ValueKind};
use policy_api::extensions::{FormConstraint, WrittenConstraint};
use policy_api::odrl::{RightOperand, Vocab};
use serde_json::Value as Json;

use crate::claims::operand::ClaimOperand;
use crate::claims::path::ClaimPath;

/// Reads the members the profile asks for.
pub(crate) struct ClaimConstraint;

impl ClaimConstraint {
    const LEFT: &'static str = "ovc:leftOperand";
    const SUBJECT_TYPE: &'static str = "ovc:credentialSubjectType";
    /// Operators that compare an order, for which a text is read as what it looks like.
    const ORDERED: [&'static str; 4] = ["odrl:lt", "odrl:lteq", "odrl:gt", "odrl:gteq"];

    pub(crate) fn read(written: &Json) -> Result<FormConstraint, String> {
        let written = WrittenConstraint::new(written);
        written.only(&[
            Self::LEFT,
            Self::SUBJECT_TYPE,
            "odrl:operator",
            "odrl:rightOperand",
        ])?;
        let path = ClaimPath::parse(written.text(Self::LEFT)?)?;
        let subject_type = written.text(Self::SUBJECT_TYPE)?.to_string();
        let operator = Vocab::key(written.text("odrl:operator")?);
        let right_operand = written.right_operand()?;
        let kind = Self::kind(&operator, &right_operand);
        Ok(FormConstraint {
            label: format!("{subject_type}:{path}"),
            operand: Arc::new(ClaimOperand::new(subject_type, path, kind)),
            operator,
            right_operand,
        })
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
