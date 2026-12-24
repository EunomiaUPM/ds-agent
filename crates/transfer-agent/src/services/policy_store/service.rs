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

//! Resolves compiled policies for an agreement from [`PolicyGroupStoreTrait`] (or remote group JSON
//! materialized locally), without re-parsing JSON-LD when the compiled group exists.

use std::str::FromStr;
use std::sync::Arc;

use chrono::Utc;
use common_access::facades::agreement::AgreementFacadeTrait;
use policy_api::compiled::{CacheKey, CompiledCache, CompiledPolicy};
use policy_api::entities::{CompiledPolicyGroup, NewCompiledPolicyGroup, PolicyTarget};
use policy_api::odrl::OdrlReader;
use policy_api::services::compiler::PolicyCompilerTrait;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_api::services::store::PolicyStoreTrait;
use policy_api::setup::FrozenExtensions;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

use crate::setup::AgentPorts;

pub struct AgreementPolicyStore {
    agreements: Arc<dyn AgreementFacadeTrait>,
    groups: Arc<dyn PolicyGroupStoreTrait>,
    compiler: Arc<dyn PolicyCompilerTrait>,
    cache: Arc<CompiledCache>,
    fetch_remote_group: bool,
}

impl AgreementPolicyStore {
    /// `fetch_remote_group` asks the agreement agent for the groups missing in `groups`.
    pub fn new(
        agreements: Arc<dyn AgreementFacadeTrait>,
        groups: Arc<dyn PolicyGroupStoreTrait>,
        fetch_remote_group: bool,
        compiler: Arc<dyn PolicyCompilerTrait>,
        cache: Arc<CompiledCache>,
    ) -> Self {
        Self {
            agreements,
            groups,
            compiler,
            cache,
            fetch_remote_group,
        }
    }

    /// Over the agent's ports, compiling with the frozen extensions.
    pub fn over(ports: &AgentPorts, extensions: &FrozenExtensions) -> Self {
        Self::new(
            ports.agreements.clone(),
            ports.policy_groups.clone(),
            ports.remote_agreements,
            extensions.compiler.clone(),
            extensions.compiled.clone(),
        )
    }

    /// Underlying policy group store shared with the dataplane policy port.
    pub fn groups(&self) -> &Arc<dyn PolicyGroupStoreTrait> {
        &self.groups
    }

    /// Loads or materializes the persisted compiled group regardless of lifecycle status.
    pub async fn load_raw_group(&self, id: &Urn) -> Outcome<Option<CompiledPolicyGroup>> {
        let group_id = CompiledPolicyGroup::agreement_group_id(id.as_str());
        if let Some(group) = self.groups.get_group(&group_id).await? {
            return Ok(Some(group));
        }
        if !self.fetch_remote_group {
            return Ok(None);
        }
        let Some(raw) = self.agreements.get_compiled_group(id).await? else {
            return Ok(None);
        };
        let remote: CompiledPolicyGroup = serde_json::from_value(raw).map_err(|e| {
            Errors::parse(format!(
                "compiled policy group of agreement {id} could not be parsed: {e}"
            ))
        })?;
        let materialized = self
            .groups
            .put_group(&NewCompiledPolicyGroup {
                group_id: remote.group_id,
                family: remote.family,
                status: remote.status,
                assigner: remote.assigner,
                assignee: remote.assignee,
                signed_at: remote.signed_at,
                valid_from: remote.valid_from,
                valid_until: remote.valid_until,
                runtime_state: remote.runtime_state,
                policies: remote.policies,
            })
            .await?;
        Ok(Some(materialized))
    }

    /// Loads the persisted compiled group and verifies that it currently holds (`ACTIVE` and within window).
    pub async fn load_group(&self, id: &Urn) -> Outcome<Option<CompiledPolicyGroup>> {
        let Some(group) = self.load_raw_group(id).await? else {
            return Ok(None);
        };
        Self::ensure_holds(id, &group)?;
        Ok(Some(group))
    }

    /// Verifies that `group` is `ACTIVE` and inside its `[valid_from, valid_until)` window.
    fn ensure_holds(id: &Urn, group: &CompiledPolicyGroup) -> Outcome<()> {
        if !group.status.is_active() {
            return Err(Errors::validation(format!(
                "agreement {id} does not hold (state: {})",
                group.status
            )));
        }
        if !group.holds_at(Utc::now()) {
            return Err(Errors::validation(format!(
                "agreement {id} is past its validity"
            )));
        }
        Ok(())
    }

    /// Fallback ODRL compilation used only when test doubles omit persisted policy groups.
    async fn compile_fallback(&self, id: &Urn) -> Outcome<CompiledPolicy> {
        let agreement = self.agreements.get_agreement(id).await?.odrl;
        let document = serde_json::to_value(&agreement)
            .map_err(|e| Errors::crazy(format!("agreement {id} does not serialize: {e}")))?;
        let policy = OdrlReader::read(&document).await?;
        self.compiler.compile_contract(&policy).map_err(|found| {
            tracing::warn!(agreement = %id, violations = %found, "agreement does not compile");
            found.into_errors()
        })
    }
}

#[async_trait::async_trait]
impl PolicyStoreTrait for AgreementPolicyStore {
    async fn policies(&self, target: &PolicyTarget) -> Outcome<Vec<Arc<CompiledPolicy>>> {
        let PolicyTarget::Agreement(id) = target else {
            return Err(Errors::crazy(format!(
                "transfer holds no policy for {target:?}"
            )));
        };
        let urn = Urn::from_str(id).map_err(|_| Errors::parse(format!("{id} is not a URN")))?;
        if let Some(group) = self.load_group(&urn).await? {
            return Ok(group.compiled_policies());
        }
        let key = CacheKey {
            kind: "agreement",
            id: id.clone(),
            version: "1".into(),
        };
        if let Some(compiled) = self.cache.get(&key) {
            return Ok(vec![compiled]);
        }
        let compiled = Arc::new(self.compile_fallback(&urn).await?);
        self.cache.insert(key, compiled.clone());
        Ok(vec![compiled])
    }
}
