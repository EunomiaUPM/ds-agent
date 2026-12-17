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

//! Thread-safe in-memory implementation of [`PolicyGroupStoreTrait`] matching PostgreSQL semantics.

use std::collections::HashMap;
use std::sync::Mutex;

use chrono::Utc;
use policy_api::entities::{
    CompiledPolicyGroup, NewCompiledPolicyGroup, PolicyGroupStatus, UseReservationOutcome,
};
use policy_api::services::group_store::PolicyGroupStoreTrait;
use serde_json::{json, Value};
use ymir_core::errors::{Outcome, RepoIntoErrors};

use crate::errors::PolicyStoreRepoErrors;

#[derive(Default)]
pub struct InMemoryPolicyGroupStore {
    groups: Mutex<HashMap<String, CompiledPolicyGroup>>,
}

impl InMemoryPolicyGroupStore {
    /// Creates an empty in-memory policy group store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Updates `runtime_state.uses` in place, coercing non-object JSON values to `{}`.
    fn set_uses(state: &mut Value, uses: u64) {
        if !state.is_object() {
            *state = json!({});
        }
        if let Some(obj) = state.as_object_mut() {
            obj.insert(CompiledPolicyGroup::USES_STATE_KEY.to_string(), json!(uses));
        }
    }
}

#[async_trait::async_trait]
impl PolicyGroupStoreTrait for InMemoryPolicyGroupStore {
    async fn put_group(&self, group: &NewCompiledPolicyGroup) -> Outcome<CompiledPolicyGroup> {
        let mut guard = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        let version = guard
            .get(&group.group_id)
            .map_or(1, |prev| prev.version + 1);
        let mut policies = group.policies.clone();
        policies.sort_by_key(|item| item.seq);
        let stored = CompiledPolicyGroup {
            group_id: group.group_id.clone(),
            family: group.family,
            status: group.status,
            assigner: group.assigner.clone(),
            assignee: group.assignee.clone(),
            signed_at: group.signed_at,
            valid_from: group.valid_from,
            valid_until: group.valid_until,
            runtime_state: group.runtime_state.clone(),
            version,
            updated_at: Utc::now(),
            policies,
        };
        guard.insert(group.group_id.clone(), stored.clone());
        Ok(stored)
    }

    async fn get_group(&self, group_id: &str) -> Outcome<Option<CompiledPolicyGroup>> {
        let guard = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        Ok(guard.get(group_id).cloned())
    }

    async fn set_group_status(&self, group_id: &str, status: PolicyGroupStatus) -> Outcome<()> {
        let mut guard = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = guard.get_mut(group_id) else {
            return Err(PolicyStoreRepoErrors::GroupNotFound(group_id.to_string()).into_errors());
        };
        entry.status = status;
        entry.version += 1;
        entry.updated_at = Utc::now();
        Ok(())
    }

    async fn delete_group(&self, group_id: &str) -> Outcome<()> {
        let mut guard = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(group_id);
        Ok(())
    }

    async fn reserve_use(
        &self,
        group_id: &str,
        limit: Option<u64>,
    ) -> Outcome<UseReservationOutcome> {
        let mut guard = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = guard.get_mut(group_id) else {
            return Err(PolicyStoreRepoErrors::GroupNotFound(group_id.to_string()).into_errors());
        };
        if !entry.status.is_active() {
            return Ok(UseReservationOutcome::Inactive {
                status: entry.status,
            });
        }
        let current = entry.current_uses();
        if let Some(max_uses) = limit {
            if current >= max_uses {
                return Ok(UseReservationOutcome::Exhausted {
                    current_uses: current,
                });
            }
        }
        let new_uses = current + 1;
        Self::set_uses(&mut entry.runtime_state, new_uses);
        let fulfilled = limit.is_some_and(|max_uses| new_uses >= max_uses);
        if fulfilled {
            entry.status = PolicyGroupStatus::Fulfilled;
        }
        entry.version += 1;
        entry.updated_at = Utc::now();
        Ok(UseReservationOutcome::Reserved {
            previous_uses: current,
            new_uses,
            fulfilled,
        })
    }

    async fn refund_use(&self, group_id: &str) -> Outcome<()> {
        let mut guard = self.groups.lock().unwrap_or_else(|e| e.into_inner());
        let Some(entry) = guard.get_mut(group_id) else {
            return Ok(());
        };
        let current = entry.current_uses();
        let new_uses = current.saturating_sub(1);
        Self::set_uses(&mut entry.runtime_state, new_uses);
        let stored_limit = entry
            .runtime_state
            .get(CompiledPolicyGroup::USAGE_LIMIT_STATE_KEY)
            .and_then(Value::as_u64);
        // Reopen `Fulfilled -> Active` only when the refunded count drops below `usage_limit`;
        // `Revoked` and `Expired` groups never reopen on refund.
        if entry.status == PolicyGroupStatus::Fulfilled
            && stored_limit.is_none_or(|max_uses| new_uses < max_uses)
        {
            entry.status = PolicyGroupStatus::Active;
        }
        entry.version += 1;
        entry.updated_at = Utc::now();
        Ok(())
    }
}
