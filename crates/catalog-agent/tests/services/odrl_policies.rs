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

use catalog_agent::data::repo::odrl_offer::MockOdrlOfferRepoTrait;
use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::commands::NewOdrlOfferCommand;
use catalog_agent::entities::odrl_offer::CatalogEntityTypes;
use catalog_agent::entities::resource_kind::ResourceKind;
use common::dsp_common::odrl::ODRL_CONTEXT_URL;
use common::test_utils::scopes::TestUsers;
use serde_json::json;

use crate::support::builders::{data_service, dataset, urn};
use crate::support::context::TestContext;

fn command(entity_type: CatalogEntityTypes) -> NewOdrlOfferCommand {
    serde_json::from_value(json!({
        "odrlOffer": {"@context": ODRL_CONTEXT_URL, "@type": "Offer", "permission": [{"action": "use"}]},
        "entityId": urn(ResourceKind::Dataset, 3).to_string(),
        "entityType": entity_type.to_string(),
    }))
    .unwrap()
}

/// An offer on a dataset the user sees is stored as the user's.
#[tokio::test]
async fn offer_on_a_seen_dataset_is_stored() {
    let mut resources = MockResourceRepoTrait::new();
    resources
        .expect_get_by_id()
        .returning(|_, _| Ok(Some(dataset(3, 1))));
    let mut offers = MockOdrlOfferRepoTrait::new();
    offers.expect_insert().returning(|o, _| Ok(o.clone()));
    let ctx = TestContext::new()
        .resource_repo(resources)
        .offer_repo(offers)
        .build();

    let stored = ctx
        .offers()
        .create(
            &TestUsers::alone("ana"),
            &command(CatalogEntityTypes::Dataset),
        )
        .await
        .unwrap();

    assert_eq!(stored.owner.user_id, "ana");
    assert_eq!(stored.entity_type, "Dataset");
    assert!(stored.id.to_string().starts_with("urn:odrl-policy:"));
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

/// Offers never sit on a catalog: POLICY_TARGET_NOT_ALLOWED, before anything is read.
#[tokio::test]
async fn offer_on_a_catalog_is_refused() {
    let ctx = TestContext::new().build();

    let refused = ctx
        .offers()
        .create(
            &TestUsers::alone("ana"),
            &command(CatalogEntityTypes::Catalog),
        )
        .await
        .unwrap_err();

    assert_eq!(refused.info().status_code.as_u16(), 400);
    assert!(format!("{refused:?}").contains("POLICY_TARGET_NOT_ALLOWED"));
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
