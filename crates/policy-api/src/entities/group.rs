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

//! Persisted compiled policy groups and their mutable runtime state, shared across PRP adapters.

use std::fmt::{self, Display, Formatter};
use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use ymir_core::errors::Errors;

use crate::compiled::CompiledPolicy;
use crate::entities::{AgreementContext, ContextPart, PolicyFamily};

/// Lifecycle status of a persisted compiled policy group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PolicyGroupStatus {
    Active,
    Fulfilled,
    Expired,
    Revoked,
    Terminated,
}

impl PolicyGroupStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Fulfilled => "FULFILLED",
            Self::Expired => "EXPIRED",
            Self::Revoked => "REVOKED",
            Self::Terminated => "TERMINATED",
        }
    }

    pub fn is_active(self) -> bool {
        self == Self::Active
    }
}

impl Display for PolicyGroupStatus {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PolicyGroupStatus {
    type Err = Errors;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.to_ascii_uppercase().as_str() {
            "ACTIVE" => Ok(Self::Active),
            "FULFILLED" => Ok(Self::Fulfilled),
            "EXPIRED" => Ok(Self::Expired),
            "REVOKED" => Ok(Self::Revoked),
            "TERMINATED" => Ok(Self::Terminated),
            other => Err(Errors::parse(format!(
                "{other} is not a policy group status"
            ))),
        }
    }
}

/// One compiled policy item belonging to a [`CompiledPolicyGroup`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledPolicyItem {
    pub seq: i32,
    pub source_id: String,
    pub engine: String,
    pub plan: Arc<CompiledPolicy>,
}

/// Group header, generic dataplane `runtime_state`, and ordered compiled plans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompiledPolicyGroup {
    pub group_id: String,
    pub family: PolicyFamily,
    pub status: PolicyGroupStatus,
    pub assigner: Option<String>,
    pub assignee: Option<String>,
    pub signed_at: Option<DateTime<Utc>>,
    pub valid_from: Option<DateTime<Utc>>,
    pub valid_until: Option<DateTime<Utc>>,
    #[serde(default = "CompiledPolicyGroup::empty_state")]
    pub runtime_state: serde_json::Value,
    pub version: i64,
    pub updated_at: DateTime<Utc>,
    pub policies: Vec<CompiledPolicyItem>,
}

impl CompiledPolicyGroup {
    pub const USES_STATE_KEY: &'static str = "uses";
    pub const USAGE_LIMIT_STATE_KEY: &'static str = "usage_limit";

    fn empty_state() -> serde_json::Value {
        serde_json::json!({})
    }

    /// Canonical group key for an agreement.
    pub fn agreement_group_id(agreement_id: &str) -> String {
        format!("agreement:{agreement_id}")
    }

    /// Canonical group key for a governed resource.
    pub fn governance_group_id(resource_id: &str) -> String {
        format!("governance:{resource_id}")
    }

    /// Ordered compiled policy plans ready for a [`PolicyDecisionPointTrait`].
    pub fn compiled_policies(&self) -> Vec<Arc<CompiledPolicy>> {
        self.policies.iter().map(|item| item.plan.clone()).collect()
    }

    /// Whether any plan in this group requires `part` in its evaluation context.
    pub fn requires_part(&self, part: ContextPart) -> bool {
        self.policies
            .iter()
            .any(|item| item.plan.required_parts().contains(&part))
    }

    /// Whether any plan in this group reads verified credentials or claims from `auth`.
    pub fn requires_credentials(&self) -> bool {
        self.requires_part(ContextPart::Credentials) || self.requires_part(ContextPart::Claims)
    }

    /// Whether any plan in this group mutates or reads `key` in `runtime_state`.
    pub fn uses_state(&self, key: &str) -> bool {
        self.policies
            .iter()
            .any(|item| item.plan.state_keys().iter().any(|k| k == key))
    }

    /// Tightest upper bound on allowed uses across the group's plans, if bounded.
    pub fn usage_limit(&self) -> Option<u64> {
        self.policies
            .iter()
            .filter_map(|item| item.plan.usage_limit())
            .min()
    }

    /// Current use count recorded in `runtime_state`.
    pub fn current_uses(&self) -> u64 {
        self.runtime_state
            .get(Self::USES_STATE_KEY)
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0)
    }

    /// Active status and inside `[valid_from, valid_until)` at `now`.
    pub fn holds_at(&self, now: DateTime<Utc>) -> bool {
        self.status.is_active()
            && self.valid_from.is_none_or(|from| now >= from)
            && self.valid_until.is_none_or(|until| now < until)
    }

    /// Builds the [`AgreementContext`] for contract evaluation from this group's header.
    pub fn agreement_context(&self, agreement_id: &str) -> AgreementContext {
        AgreementContext {
            id: agreement_id.to_string(),
            assigner: self.assigner.clone().unwrap_or_default(),
            assignee: self.assignee.clone().unwrap_or_default(),
            signed_at: self.signed_at,
            valid_until: self.valid_until,
            active: self.status.is_active(),
        }
    }
}

/// Write payload to persist or replace a compiled policy group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCompiledPolicyGroup {
    pub group_id: String,
    pub family: PolicyFamily,
    pub status: PolicyGroupStatus,
    pub assigner: Option<String>,
    pub assignee: Option<String>,
    pub signed_at: Option<DateTime<Utc>>,
    pub valid_from: Option<DateTime<Utc>>,
    pub valid_until: Option<DateTime<Utc>>,
    pub runtime_state: serde_json::Value,
    pub policies: Vec<CompiledPolicyItem>,
}

impl NewCompiledPolicyGroup {
    /// Builds the initial `runtime_state` JSON for a set of compiled plans.
    pub fn initial_runtime_state(plans: &[Arc<CompiledPolicy>]) -> serde_json::Value {
        let uses_count = plans.iter().any(|p| {
            p.state_keys()
                .iter()
                .any(|k| k == CompiledPolicyGroup::USES_STATE_KEY)
        });
        if !uses_count {
            return serde_json::json!({});
        }
        match plans.iter().filter_map(|p| p.usage_limit()).min() {
            Some(limit) => serde_json::json!({
                CompiledPolicyGroup::USES_STATE_KEY: 0_u64,
                CompiledPolicyGroup::USAGE_LIMIT_STATE_KEY: limit,
            }),
            None => serde_json::json!({
                CompiledPolicyGroup::USES_STATE_KEY: 0_u64,
            }),
        }
    }
}

/// Result of an atomic use reservation against `runtime_state`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseReservationOutcome {
    /// One use was reserved; `fulfilled` is true when `new_uses` reached the group's limit.
    Reserved {
        previous_uses: u64,
        new_uses: u64,
        fulfilled: bool,
    },
    /// The group's use limit was already reached.
    Exhausted { current_uses: u64 },
    /// The group is no longer `ACTIVE`.
    Inactive { status: PolicyGroupStatus },
}
