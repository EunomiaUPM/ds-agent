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

//! OfferPolicyStore over a mocked catalog and the frozen core pieces.

use std::sync::Arc;

use chrono::TimeDelta;

use common::facades::catalog::{CatalogOffer, MockCatalogFacadeTrait};
use negotiation_agent::services::policy_store::OfferPolicyStore;
use policy_api::entities::PolicyTarget;
use policy_api::services::store::PolicyStoreTrait;
use serde_json::{Value, json};

use crate::support::extensions::TestExtensions;

const OFFER: &str = "urn:uuid:55555555-5555-4555-8555-000000000001";
const DATASET: &str = "urn:dataset:1";

fn store(odrl: Value) -> OfferPolicyStore {
    let mut catalog = MockCatalogFacadeTrait::new();
    catalog.expect_get_offer().returning(move |id| {
        Ok(CatalogOffer {
            id: id.to_string(),
            entity: DATASET.into(),
            entity_type: "Dataset".into(),
            odrl_offer: odrl.clone(),
        })
    });
    let ext = TestExtensions::frozen();
    OfferPolicyStore::new(
        Arc::new(catalog),
        ext.compiler.clone(),
        ext.compiled.clone(),
        TimeDelta::days(365),
    )
}

fn offer() -> PolicyTarget {
    PolicyTarget::Offer {
        offer: OFFER.into(),
        dataset: DATASET.into(),
    }
}

/// A published offer compiles under its own id.
#[tokio::test]
async fn published_offer_compiles() {
    let store = store(json!({"permission": [{"action": "use"}]}));
    let policies = store.policies(&offer()).await.unwrap();
    assert_eq!(policies.len(), 1);
    assert_eq!(policies[0].id(), OFFER);
}

/// An offer outside the subset is refused, not decided.
#[tokio::test]
async fn an_offer_that_does_not_compile_is_refused() {
    let store = store(json!({"permission": [{"action": "odrl:print"}]}));
    assert!(store.policies(&offer()).await.is_err());
}

/// Negotiation holds no agreement policies.
#[tokio::test]
async fn other_targets_are_refused() {
    let store = store(json!({}));
    assert!(
        store
            .policies(&PolicyTarget::Agreement("urn:agreement:1".into()))
            .await
            .is_err()
    );
}

/// An offer asking more than the connector lets an agreement hold is refused.
#[tokio::test]
async fn an_offer_beyond_the_connector_limit_is_refused() {
    let store = store(json!({"permission": [{"action": "use", "constraint": [
        {"leftOperand": "eunomia:sinceAgreement", "operator": "lteq", "rightOperand": "P2Y"}
    ]}]}));
    assert!(store.policies(&offer()).await.is_err());
}
