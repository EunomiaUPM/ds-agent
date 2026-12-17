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

//! OdrlPolicyService over mocked repositories: an offer sits on a seen resource of its kind.

use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::commands::NewOdrlOfferCommand;
use catalog_agent::entities::odrl_offer::{CatalogEntityTypes, OdrlOffer};
use catalog_agent::entities::resource_kind::ResourceKind;
use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use common::test_utils::scopes::TestUsers;
use serde_json::{json, Value};
use ymir_core::errors::Outcome;

use crate::support::builders::{data_service, dataset, id, urn};
use crate::support::context::TestContext;
use crate::support::tree::{only, Tree};

fn command(entity_type: CatalogEntityTypes) -> NewOdrlOfferCommand {
    serde_json::from_value(json!({
        "odrlOffer": {"@context": ODRL_CONTEXT_URL, "@type": "Offer", "permission": [{"action": "use"}]},
        "entityId": urn(ResourceKind::Dataset, 3).to_string(),
        "entityType": entity_type.to_string(),
    }))
    .unwrap()
}

/// Creates an offer permitting `use` under `constraints` over `tree`, storing it as given.
async fn create(
    tree: Tree,
    kind: ResourceKind,
    n: u32,
    constraints: &[Value],
) -> Outcome<OdrlOffer> {
    let (resources, mut offers, clauses) = tree.repos();
    offers.expect_insert().returning(|o, _| Ok(o.clone()));
    let mut permission = json!({"action": "use"});
    if !constraints.is_empty() {
        permission["constraint"] = json!(constraints);
    }
    let command: NewOdrlOfferCommand = serde_json::from_value(json!({
        "odrlOffer": {"@context": ODRL_CONTEXT_URL, "@type": "Offer", "permission": [permission]},
        "entityId": urn(kind, n).to_string(),
        "entityType": kind.term(),
    }))
    .unwrap();
    TestContext::new()
        .resource_repo(resources)
        .offer_repo(offers)
        .clause_repo(clauses)
        .build()
        .offers()
        .create(&TestUsers::alone("ana"), &command)
        .await
}

/// An offer on a dataset the user sees is stored as the user's.
#[tokio::test]
async fn offer_on_a_seen_dataset_is_stored() {
    let stored = create(Tree::new(), ResourceKind::Dataset, 3, &[])
        .await
        .unwrap();

    assert_eq!(stored.owner.user_id, "ana");
    assert_eq!(stored.entity_type, "Dataset");
    assert!(stored.id.to_string().starts_with("urn:odrl-policy:"));
}

/// An offer on a catalog is stored as written: each dataset below gets it on read.
#[tokio::test]
async fn offer_on_a_catalog_is_stored() {
    let stored = create(Tree::new(), ResourceKind::Catalog, 5, &[])
        .await
        .unwrap();

    assert_eq!(stored.entity, urn(ResourceKind::Catalog, 5));
    assert_eq!(stored.entity_type, "Catalog");
}

/// An offer the clauses above it contradict is refused, saying whose clauses they are.
#[tokio::test]
async fn offer_the_clauses_contradict_is_refused() {
    let tree = Tree::new().clauses(1, json!({"constraint": [only("did:web:lab")]}));

    let refused = create(tree, ResourceKind::Dataset, 6, &[only("did:web:other")])
        .await
        .unwrap_err();

    assert_eq!(refused.info().status_code.as_u16(), 400);
    let message = &refused.info().reasons[0].message;
    assert!(message.contains("POLICY_CONTRADICTION"), "{message}");
    assert!(message.contains(&id(ResourceKind::Catalog, 1)), "{message}");
}

/// An offer on the main catalog has to hold in every catalog that inherits it.
#[tokio::test]
async fn main_catalog_offer_holds_in_every_catalog() {
    let tree = Tree::new().clauses(5, json!({"constraint": [only("did:web:lab")]}));

    let refused = create(tree, ResourceKind::Catalog, 1, &[only("did:web:other")])
        .await
        .unwrap_err();

    assert!(refused.info().reasons[0]
        .message
        .contains(&id(ResourceKind::Catalog, 5)));
}

/// An offer naming the wrong kind, or a resource the user cannot see, is refused unstored.
#[tokio::test]
async fn offer_on_the_wrong_resource_is_refused() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(data_service(3, 1))));
    let ctx = TestContext::new().resource_repo(resources).build();

    let refused = ctx
        .offers()
        .create(
            &TestUsers::alone("ana"),
            &command(CatalogEntityTypes::Dataset),
        )
        .await
        .unwrap_err();

    assert_eq!(refused.info().status_code.as_u16(), 400);
}

/// Distributions and data services carry no offer: POLICY_TARGET_NOT_ALLOWED, before any read.
#[tokio::test]
async fn offer_below_a_dataset_is_refused() {
    let ctx = TestContext::new().build();
    for kind in [
        CatalogEntityTypes::Distribution,
        CatalogEntityTypes::DataService,
    ] {
        let refused = ctx
            .offers()
            .create(&TestUsers::alone("ana"), &command(kind))
            .await
            .unwrap_err();

        assert_eq!(refused.info().status_code.as_u16(), 400);
        assert!(format!("{refused:?}").contains("POLICY_TARGET_NOT_ALLOWED"));
    }
}

/// An offer over a term nothing evaluates is refused unstored.
#[tokio::test]
async fn offer_that_does_not_compile_is_refused() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(dataset(3, 1))));
    let ctx = TestContext::new().resource_repo(resources).build();
    let mut command = command(CatalogEntityTypes::Dataset);
    command.odrl_offer = serde_json::from_value(json!({
        "@context": ODRL_CONTEXT_URL, "@type": "Offer",
        "permission": [{"action": "use", "constraint": [
            {"leftOperand": "odrl:spatial", "operator": "eq", "rightOperand": "ES"}
        ]}]
    }))
    .unwrap();

    let refused = ctx
        .offers()
        .create(&TestUsers::alone("ana"), &command)
        .await
        .unwrap_err();

    assert_eq!(refused.info().status_code.as_u16(), 400);
}

/// An offer longer than the connector lets an agreement hold is refused when saved.
#[tokio::test]
async fn offer_beyond_the_maximum_duration_is_refused() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(dataset(3, 1))));
    let ctx = TestContext::new().resource_repo(resources).build();
    let mut offer = serde_json::to_value(json!({
        "odrlOffer": {"@context": ODRL_CONTEXT_URL, "@type": "Offer", "permission": []},
        "entityId": urn(ResourceKind::Dataset, 3).to_string(),
        "entityType": "Dataset",
    }))
    .unwrap();
    offer["odrlOffer"]["permission"] = json!([{"action": "use", "constraint": [
        {"leftOperand": "eunomia:sinceAgreement", "operator": "lteq", "rightOperand": "P2Y"}
    ]}]);

    let refused = ctx
        .offers()
        .create(
            &TestUsers::alone("ana"),
            &serde_json::from_value(offer).unwrap(),
        )
        .await
        .unwrap_err();

    assert_eq!(refused.info().status_code.as_u16(), 400);
    assert!(
        format!("{refused:?}").contains("exceed the connector maximum"),
        "{refused:?}"
    );
}
