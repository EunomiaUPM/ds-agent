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

//! The policies of a resource for the policy stage: its governance chain, compiled.

use std::str::FromStr;
use std::sync::Arc;

use policy_api::compiled::CompiledPolicy;
use policy_api::entities::PolicyTarget;
use policy_api::services::store::PolicyStoreTrait;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_oauth::OwnerScope;

use crate::services::governance::service::GovernanceService;
use crate::services::governance::GovernanceServiceTrait;
use crate::setup::context::AppContext;

pub struct GovernancePolicyStore {
    ctx: Arc<AppContext>,
    governance: GovernanceService,
}

impl GovernancePolicyStore {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self {
            governance: GovernanceService::new(ctx.clone()),
            ctx,
        }
    }
}

#[async_trait::async_trait]
impl PolicyStoreTrait for GovernancePolicyStore {
    async fn policies(&self, target: &PolicyTarget) -> Outcome<Vec<Arc<CompiledPolicy>>> {
        let PolicyTarget::Resource(id) = target else {
            return Err(Errors::crazy(format!(
                "the catalog holds no policy for {target:?}"
            )));
        };
        let urn = Urn::from_str(id).map_err(|_| Errors::parse(format!("{id} is not a URN")))?;
        let resource = self
            .ctx
            .repos
            .resource_repo()
            .get_by_id(&OwnerScope::All, &urn)
            .await?
            .ok_or_else(|| Errors::missing_resource(id.clone(), "resource not found"))?;
        let mut compiled = Vec::new();
        for policy in self.governance.chain(&resource).await? {
            compiled.push(self.governance.compiled(&policy).await?);
        }
        Ok(compiled)
    }
}
