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

//! Reads the agreement through the negotiation facade and compiles it; an agreement never
//! changes, so its compiled form is cached by id.

use std::str::FromStr;
use std::sync::Arc;

use common::facades::negotiation::NegotiationFacadeTrait;
use policy_api::compiled::{CacheKey, CompiledCache, CompiledPolicy, PolicyCompiler};
use policy_api::entities::PolicyTarget;
use policy_api::odrl::OdrlReader;
use policy_api::services::store::PolicyStoreTrait;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

pub struct AgreementPolicyStore {
    negotiation: Arc<dyn NegotiationFacadeTrait>,
    compiler: Arc<PolicyCompiler>,
    cache: Arc<CompiledCache>,
}

impl AgreementPolicyStore {
    pub fn new(
        negotiation: Arc<dyn NegotiationFacadeTrait>,
        compiler: Arc<PolicyCompiler>,
        cache: Arc<CompiledCache>,
    ) -> Self {
        Self {
            negotiation,
            compiler,
            cache,
        }
    }

    async fn compile(&self, id: &Urn) -> Outcome<CompiledPolicy> {
        let agreement = self.negotiation.get_agreement(id).await?;
        let document = serde_json::to_value(&agreement)
            .map_err(|e| Errors::crazy(format!("agreement {id} does not serialize: {e}")))?;
        let policy = OdrlReader::read(&document).await?;
        self.compiler.compile(&policy).map_err(|found| {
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
        let key = CacheKey {
            kind: "agreement",
            id: id.clone(),
            version: "1".into(),
        };
        if let Some(compiled) = self.cache.get(&key) {
            return Ok(vec![compiled]);
        }
        let urn = Urn::from_str(id).map_err(|_| Errors::parse(format!("{id} is not a URN")))?;
        let compiled = Arc::new(self.compile(&urn).await?);
        self.cache.insert(key, compiled.clone());
        Ok(vec![compiled])
    }
}
