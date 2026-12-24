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

//! How long an agreement holds when its policy says nothing, and the most it may hold.

use chrono::TimeDelta;
use policy_spi::entities::Value;
use serde::{Deserialize, Serialize};
use ymir_core::errors::{Errors, Outcome};

/// ISO 8601 durations, read when a process boots.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct AgreementLimits {
    pub default_duration: String,
    pub max_duration: String,
}

impl AgreementLimits {
    /// How long one holds when its policy says nothing.
    pub fn usual(&self) -> Outcome<TimeDelta> {
        Self::read(&self.default_duration)
    }

    /// The most one may hold.
    pub fn longest(&self) -> Outcome<TimeDelta> {
        Self::read(&self.max_duration)
    }

    fn read(raw: &str) -> Outcome<TimeDelta> {
        Value::parse_duration(raw)
            .map_err(|e| Errors::parse(format!("agreement duration {raw}: {e}")))
    }
}

impl Default for AgreementLimits {
    fn default() -> Self {
        Self {
            default_duration: "P180D".into(),
            max_duration: "P365D".into(),
        }
    }
}
