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

//! Reads the offer from the catalog and compiles it; the compiled form is cached by the offer
//! and a digest of its content, so an edited offer compiles again.

use std::str::FromStr;
use std::sync::Arc;

use chrono::TimeDelta;
use common::facades::catalog::{CatalogFacadeTrait, CatalogOffer};
use policy_api::compiled::{CacheKey, CompiledCache, CompiledPolicy, PolicyCompiler};
use policy_api::entities::PolicyTarget;
use policy_api::odrl::OdrlReader;
use policy_api::services::store::PolicyStoreTrait;
use serde_json::Value;
use sha2::{Digest, Sha256};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

pub struct OfferPolicyStore {
    catalog: Arc<dyn CatalogFacadeTrait>,
    compiler: Arc<PolicyCompiler>,
    cache: Arc<CompiledCache>,
    /// The longest an agreement may hold; an offer asking more is refused.
    max: TimeDelta,
}

impl OfferPolicyStore {
    pub fn new(
        catalog: Arc<dyn CatalogFacadeTrait>,
        compiler: Arc<PolicyCompiler>,
        cache: Arc<CompiledCache>,
        max: TimeDelta,
    ) -> Self {
        Self {
            catalog,
            compiler,
            cache,
            max,
        }
    }

    /// The stored ODRL with the identity the catalog keeps beside it: its id and its target.
    fn document(offer: &CatalogOffer) -> Value {
        let mut document = match &offer.odrl_offer {
            Value::Object(members) => members.clone(),
            _ => serde_json::Map::new(),
        };
        document.insert("@id".into(), Value::String(offer.id.clone()));
        document.insert("@type".into(), Value::String("Offer".into()));
        document
            .entry("target")
            .or_insert_with(|| Value::String(offer.entity.clone()));
        Value::Object(document)
    }

    fn digest(document: &Value) -> String {
        hex::encode(Sha256::digest(document.to_string().as_bytes()))
    }
}

#[async_trait::async_trait]
impl PolicyStoreTrait for OfferPolicyStore {
    async fn policies(&self, target: &PolicyTarget) -> Outcome<Vec<Arc<CompiledPolicy>>> {
        let PolicyTarget::Offer { offer, .. } = target else {
            return Err(Errors::crazy(format!(
                "negotiation holds no policy for {target:?}"
            )));
        };
        let id =
            Urn::from_str(offer).map_err(|_| Errors::parse(format!("{offer} is not a URN")))?;
        let document = Self::document(&self.catalog.get_offer(&id).await?);
        let key = CacheKey {
            kind: "offer",
            id: offer.clone(),
            version: Self::digest(&document),
        };
        if let Some(compiled) = self.cache.get(&key) {
            return Ok(vec![compiled]);
        }
        let policy = OdrlReader::read(&document).await?;
        let compiled = Arc::new(self.compiler.compile_within(&policy, self.max).map_err(
            |found| {
                tracing::warn!(offer, violations = %found, "offer does not compile");
                found.into_errors()
            },
        )?);
        self.cache.insert(key, compiled.clone());
        Ok(vec![compiled])
    }
}
