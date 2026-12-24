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

//! Measures the claim in the credentials auth verified for the peer.

use policy_spi::entities::{ContextPart, EvalContext, Value, ValueKind, VerifiedCredential};
use policy_spi::extensions::LeftOperandTrait;
use ymir_core::errors::{Errors, Outcome};

use crate::claims::path::ClaimPath;

pub struct ClaimOperand {
    subject_type: String,
    path: ClaimPath,
    kind: ValueKind,
}

impl ClaimOperand {
    pub fn new(subject_type: String, path: ClaimPath, kind: ValueKind) -> Self {
        Self {
            subject_type,
            path,
            kind,
        }
    }

    /// Whether the credential, or what it is about, has the type the constraint asks for.
    fn is_asked(&self, credential: &VerifiedCredential) -> bool {
        let asked = |t: &serde_json::Value| t.as_str() == Some(self.subject_type.as_str());
        let subjects = match credential
            .claims
            .as_ref()
            .and_then(|c| c.get("credentialSubject"))
        {
            Some(serde_json::Value::Array(many)) => many.as_slice(),
            Some(one) => std::slice::from_ref(one),
            None => &[],
        };
        credential.types.contains(&self.subject_type)
            || subjects
                .iter()
                .filter_map(|s| s.get("type").or_else(|| s.get("@type")))
                .any(|t| match t {
                    serde_json::Value::Array(many) => many.iter().any(asked),
                    one => asked(one),
                })
    }

    /// A claim as a value of the kind it is compared with; numbers compared as text are text.
    fn value_of(&self, claim: &serde_json::Value) -> Outcome<Value> {
        let plain = ["@value", "@id", "id"]
            .into_iter()
            .find_map(|member| claim.get(member))
            .unwrap_or(claim);
        let read = match (self.kind, plain) {
            (ValueKind::Text, serde_json::Value::Number(n)) => Ok(Value::Text(n.to_string())),
            (ValueKind::Text, serde_json::Value::Bool(b)) => Ok(Value::Text(b.to_string())),
            (kind, plain) => Value::parse(kind, plain),
        };
        read.map_err(|e| Errors::parse(format!("the claim {}: {e}", self.path)))
    }
}

#[async_trait::async_trait]
impl LeftOperandTrait for ClaimOperand {
    fn kind(&self) -> ValueKind {
        self.kind
    }

    fn needs(&self) -> &'static [ContextPart] {
        &[ContextPart::Claims]
    }

    fn measures_set(&self) -> bool {
        true
    }

    /// Every value of the claim. None at all is an error, which denies in a permission and in a
    /// prohibition: not showing the credential must not get around it.
    async fn value(&self, cx: &EvalContext) -> Outcome<Value> {
        let mut values = Vec::new();
        for credential in cx.credentials()?.iter().filter(|c| self.is_asked(c)) {
            let claims = credential.claims.as_ref().ok_or_else(|| {
                Errors::crazy(format!(
                    "only the type of a {} credential is known",
                    self.subject_type
                ))
            })?;
            for claim in self.path.select(claims) {
                values.push(self.value_of(claim)?);
            }
        }
        if values.is_empty() {
            return Err(Errors::validation(format!(
                "no {} credential of the peer says {}",
                self.subject_type, self.path
            )));
        }
        Ok(Value::List(values))
    }
}
