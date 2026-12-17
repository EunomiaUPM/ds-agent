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

//! What a dataset inherits: the id an inherited offer takes and how clauses join its rules.

use catalog_agent::entities::clauses::ClauseRules;
use catalog_agent::entities::effective_offer::{EffectiveOffer, Inheritance};
use catalog_agent::entities::resource_kind::ResourceKind;
use common::dsp_common::odrl::OdrlPolicyInfo;
use serde_json::json;

use crate::support::builders::{id, offer, urn};
use crate::support::tree::{clauses, only};

fn inheritance() -> Inheritance {
    Inheritance::new(
        Some(id(ResourceKind::Catalog, 1)),
        vec![
            offer(1, &urn(ResourceKind::Catalog, 1)),
            offer(5, &urn(ResourceKind::Catalog, 5)),
        ],
        vec![
            clauses(1, json!({"prohibition": [{"action": "distribute"}]})),
            clauses(5, json!({"constraint": [only("did:web:lab")]})),
        ],
    )
}

/// The derived id is a UUID URN, the same every time and one per dataset.
#[test]
fn derived_id_is_stable_and_one_per_dataset() {
    let on_catalog = offer(1, &urn(ResourceKind::Catalog, 1)).id;
    let derived = EffectiveOffer::derived_id(&on_catalog, &urn(ResourceKind::Dataset, 3));

    assert!(derived.to_string().starts_with("urn:uuid:"));
    assert_eq!(
        derived,
        EffectiveOffer::derived_id(&on_catalog, &urn(ResourceKind::Dataset, 3))
    );
    assert_ne!(
        derived,
        EffectiveOffer::derived_id(&on_catalog, &urn(ResourceKind::Dataset, 6))
    );
}

/// A dataset keeps its own offers under their id and inherits those of both catalogs above.
#[test]
fn dataset_has_its_own_and_every_inherited_offer() {
    let dataset = urn(ResourceKind::Dataset, 6);
    let own = [offer(9, &dataset)];
    let catalog = id(ResourceKind::Catalog, 5);

    let inheritance = inheritance();
    let effective = inheritance.effective(&own, &dataset, &catalog).unwrap();

    assert_eq!(effective.len(), 3);
    assert_eq!(effective[0].offer.id, own[0].id);
    assert_eq!(effective[0].inherited_from, None);
    assert_eq!(
        effective[1].inherited_from,
        Some(urn(ResourceKind::Catalog, 5))
    );
    assert_eq!(
        effective[2].inherited_from,
        Some(urn(ResourceKind::Catalog, 1))
    );
    assert!(effective.iter().all(|e| e.offer.entity == dataset));
    assert!(effective.iter().all(|e| e.offer.entity_type == "Dataset"));
}

/// Clauses of both catalogs join every offer, flat and nearest first.
#[test]
fn clauses_of_every_catalog_above_join_the_rules() {
    let dataset = urn(ResourceKind::Dataset, 6);
    let mut own = offer(9, &dataset);
    own.odrl_offer = json!({"permission": [
        {"action": "use", "constraint": [only("did:web:lab")]},
        {"action": "read"}
    ]});

    let effective = inheritance()
        .apply(&own, &dataset, &id(ResourceKind::Catalog, 5))
        .unwrap();

    assert_eq!(
        effective.offer.odrl_offer,
        json!({
            "permission": [
                {"action": "use", "constraint": [only("did:web:lab")]},
                {"action": "read", "constraint": [only("did:web:lab")]}
            ],
            "prohibition": [{"action": "distribute"}]
        })
    );
    assert_eq!(
        effective.clauses_from,
        [id(ResourceKind::Catalog, 5), id(ResourceKind::Catalog, 1)]
    );
}

/// Conditions of an extension package join each permission, and commitments the policy, once.
#[test]
fn package_conditions_and_commitments_join_too() {
    let member = |path: &str| json!({"ovc:leftOperand": path});
    let clauses: ClauseRules = serde_json::from_value(json!({
        "ovc:constraint": [member("$.a"), member("$.b")],
        "obligation": [{"action": "eth:publishModelCard"}]
    }))
    .unwrap();
    let mut rules: OdrlPolicyInfo = serde_json::from_value(json!({
        "permission": [{"action": "use", "ovc:constraint": [member("$.a")]}, {"action": "read"}]
    }))
    .unwrap();

    clauses.add_to(&mut rules);
    clauses.add_to(&mut rules);

    let both = json!([member("$.a"), member("$.b")]);
    assert_eq!(
        serde_json::to_value(rules).unwrap(),
        json!({
            "permission": [
                {"action": "use", "ovc:constraint": both},
                {"action": "read", "ovc:constraint": both}
            ],
            "obligation": [{"action": "eth:publishModelCard"}]
        })
    );
}

/// A dataset of the main catalog inherits from it once.
#[test]
fn main_catalog_passes_down_once() {
    let dataset = urn(ResourceKind::Dataset, 3);
    let inheritance = inheritance();

    let effective = inheritance
        .effective(&[], &dataset, &id(ResourceKind::Catalog, 1))
        .unwrap();

    assert_eq!(effective.len(), 1);
    assert_eq!(effective[0].clauses_from, [id(ResourceKind::Catalog, 1)]);
}
