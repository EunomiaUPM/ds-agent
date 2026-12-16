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

//! Attribute resolver port (PIP): lets any PDP engine measure registered operands and external oracles.

use std::sync::Arc;

use crate::compiled::MeasureSource;
use crate::entities::{EvalContext, Value};
use crate::extensions::{LeftOperandTrait, PolicyExtensions};

/// Outcome of asking a PIP for one attribute during an evaluation.
#[derive(Debug, Clone, PartialEq)]
pub enum AttributeMeasure {
    Value(Value),
    Pending,
    Unknown,
}

/// Resolves policy attributes on demand so PDP engines stay decoupled from PIP implementations.
#[mockall::automock]
#[async_trait::async_trait]
pub trait AttributeResolverTrait: Send + Sync {
    /// Looks up or reconstructs the [`LeftOperandTrait`] backing `source`.
    fn operand(&self, source: &MeasureSource) -> Option<Arc<dyn LeftOperandTrait>>;

    /// Measures `source` against `cx`, returning `Pending` if required context parts are absent.
    async fn measure(&self, source: &MeasureSource, cx: &EvalContext) -> AttributeMeasure;
}

#[async_trait::async_trait]
impl AttributeResolverTrait for PolicyExtensions {
    fn operand(&self, source: &MeasureSource) -> Option<Arc<dyn LeftOperandTrait>> {
        self.resolve_measure(source)
    }

    async fn measure(&self, source: &MeasureSource, cx: &EvalContext) -> AttributeMeasure {
        let Some(piece) = self.resolve_measure(source) else {
            return AttributeMeasure::Unknown;
        };
        if !piece.needs().iter().all(|need| cx.has(*need)) {
            return AttributeMeasure::Pending;
        }
        match piece.value(cx).await {
            Ok(value) => AttributeMeasure::Value(value),
            Err(_) => AttributeMeasure::Unknown,
        }
    }
}
