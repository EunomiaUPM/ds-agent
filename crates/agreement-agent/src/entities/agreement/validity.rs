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

//! How long an agreement holds: the end of its policy's window, capped by the connector's maximum,
//! or the default duration when the policy says nothing of time (A7).

use chrono::{DateTime, TimeDelta, Utc};
use common::config::types::agreement_limits::AgreementLimits;
use policy_api::compiled::CompiledPolicy;
use policy_api::entities::Value;
use ymir_core::errors::{Errors, Outcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgreementValidity {
    default: TimeDelta,
    max: TimeDelta,
}

impl AgreementValidity {
    pub fn new(default: TimeDelta, max: TimeDelta) -> Self {
        Self {
            default: default.min(max),
            max,
        }
    }

    /// Reads the configured ISO 8601 durations.
    pub fn from_limits(limits: &AgreementLimits) -> Outcome<Self> {
        let read = |raw: &str| {
            Value::parse_duration(raw)
                .map_err(|e| Errors::parse(format!("agreement duration {raw}: {e}")))
        };
        Ok(Self::new(
            read(&limits.default_duration)?,
            read(&limits.max_duration)?,
        ))
    }

    /// The first of the policy's window end and the maximum; the default without a window.
    pub fn valid_until(
        &self,
        policy: Option<&CompiledPolicy>,
        signed_at: DateTime<Utc>,
    ) -> DateTime<Utc> {
        let cap = signed_at + self.max;
        match policy.and_then(|p| p.valid_until(signed_at)) {
            Some(end) => end.min(cap),
            None => signed_at + self.default,
        }
    }
}

impl Default for AgreementValidity {
    fn default() -> Self {
        Self::new(TimeDelta::days(180), TimeDelta::days(365))
    }
}
