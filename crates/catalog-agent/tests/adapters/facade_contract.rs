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

//! CatalogFacadeTrait: the facade of the catalog's process and the one over its management API
//! answer alike, against the agent's real routes and doors.

use std::sync::Arc;

use catalog_agent::data::repo::governance::MockGovernanceRepoTrait;
use catalog_agent::entities::effective_offer::EffectiveOffer;
use catalog_agent::entities::governance::GovernancePolicy;
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::facades::CatalogLocalFacade;
use catalog_agent::setup::admin_module::AdminModule;
use catalog_agent::setup::context::AppContext;
use catalog_api::{Capability, CatalogFacadeTrait, CatalogRemoteFacade};
use common_test_utils::contract::{SameAnswer, ServedAgent};
use serde_json::json;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_module_loader::AgentModuleTrait;

use crate::support::builders::{dataset, distribution, id, offer, urn};
use crate::support::tree::{only, Tree};

const PEER: &str = "did:web:lab%3A3000";

async fn facades(ctx: Arc<AppContext>) -> (CatalogLocalFacade, CatalogRemoteFacade) {
    let (path, routes) = AdminModule::new(ctx.clone()).http().unwrap();
    let served = ServedAgent::serve(&path, routes).await;
    let remote = CatalogRemoteFacade::new(&served.address, served.vault);
    (CatalogLocalFacade::new(ctx), remote)
}

/// Dataset 3 with distribution 4, and dataset 7, a draft.
fn tree() -> Tree {
    Tree::new()
        .with(distribution(4, 3, 2, "http+pull"))
        .with(dataset(7, 1).with_publication(true))
}

fn assert_missing<T: std::fmt::Debug>(answer: Outcome<T>) {
    let missing = matches!(answer, Err(Errors::MissingResourceError { .. }));
    assert!(missing, "{answer:?}");
}

/// A dataset names its catalog, its title and whether it is a draft.
#[tokio::test]
async fn datasets_are_read_alike() {
    let (local, remote) = facades(tree().context().build()).await;
    for (n, draft) in [(3, false), (7, true)] {
        let asked = urn(ResourceKind::Dataset, n);
        let answers = (
            local.get_dataset(&asked).await,
            remote.get_dataset(&asked).await,
        );
        let found = SameAnswer::of(answers.0, answers.1).unwrap();
        assert_eq!(found.catalog_id, id(ResourceKind::Catalog, 1));
        assert_eq!(
            found.dct_title.as_deref(),
            Some(format!("dataset-{n}").as_str())
        );
        assert_eq!(found.draft, draft);
    }
    let none = urn(ResourceKind::Dataset, 99);
    let answers = (
        local.get_dataset(&none).await,
        remote.get_dataset(&none).await,
    );
    assert_missing(SameAnswer::of(answers.0, answers.1));
}

/// A distribution is the same by id, by format and among those of its dataset.
#[tokio::test]
async fn distributions_are_read_alike() {
    let (local, remote) = facades(tree().context().build()).await;
    let system = UserInfo::system();
    let asked = urn(ResourceKind::Distribution, 4);
    let of = urn(ResourceKind::Dataset, 3);

    let by_id = SameAnswer::of(
        local.get_distribution(&system, &asked).await,
        remote.get_distribution(&system, &asked).await,
    );
    let by_id = by_id.unwrap();
    assert_eq!(by_id.dataset_id, of.to_string());
    assert_eq!(by_id.dct_format.as_deref(), Some("http+pull"));
    assert_eq!(by_id.dcat_access_service, id(ResourceKind::DataService, 2));

    let by_format = SameAnswer::of(
        local.get_distribution_by_format(&of, "http+pull").await,
        remote.get_distribution_by_format(&of, "http+pull").await,
    );
    assert_eq!(by_format.unwrap(), by_id);

    let all = (
        local.get_distributions(&of).await,
        remote.get_distributions(&of).await,
    );
    assert_eq!(SameAnswer::of(all.0, all.1).unwrap(), vec![by_id]);
}

/// A distribution that is not there is missing, and a dataset without any has an empty list.
#[tokio::test]
async fn missing_distributions_are_missing_alike() {
    let (local, remote) = facades(tree().context().build()).await;
    let system = UserInfo::system();
    let none = urn(ResourceKind::Distribution, 99);
    assert_missing(SameAnswer::of(
        local.get_distribution(&system, &none).await,
        remote.get_distribution(&system, &none).await,
    ));
    let of = urn(ResourceKind::Dataset, 3);
    assert_missing(SameAnswer::of(
        local.get_distribution_by_format(&of, "http+push").await,
        remote.get_distribution_by_format(&of, "http+push").await,
    ));
    let bare = urn(ResourceKind::Dataset, 6);
    let answers = (
        local.get_distributions(&bare).await,
        remote.get_distributions(&bare).await,
    );
    assert!(SameAnswer::of(answers.0, answers.1).unwrap().is_empty());
}

/// An offer comes as its dataset publishes it, own or inherited; one on a draft is missing.
#[tokio::test]
async fn offers_are_read_alike() {
    let tree = tree()
        .offer(1, ResourceKind::Dataset, 3, &[only(PEER)])
        .offer(2, ResourceKind::Dataset, 7, &[])
        .offer(3, ResourceKind::Catalog, 5, &[]);
    let (local, remote) = facades(tree.context().build()).await;
    let of = urn(ResourceKind::Dataset, 3);
    let own = offer(1, &of).id;
    let found = SameAnswer::of(
        local.get_offer(&own, None).await,
        remote.get_offer(&own, None).await,
    );
    let found = found.unwrap();
    assert_eq!(found.entity, of.to_string());
    assert_eq!(found.odrl_offer["permission"][0]["action"], "use");

    let below = urn(ResourceKind::Dataset, 6);
    let derived = EffectiveOffer::derived_id(&offer(3, &below).id, &below);
    let inherited = SameAnswer::of(
        local.get_offer(&derived, Some(&below)).await,
        remote.get_offer(&derived, Some(&below)).await,
    );
    assert_eq!(inherited.unwrap().entity, below.to_string());

    for n in [2, 99] {
        let refused = offer(n, &of).id;
        assert_missing(SameAnswer::of(
            local.get_offer(&refused, None).await,
            remote.get_offer(&refused, None).await,
        ));
    }
}

/// What a peer is granted, whatever its participant id is written with.
#[tokio::test]
async fn governance_is_decided_alike() {
    let mut policies = MockGovernanceRepoTrait::new();
    policies.expect_of_resources().returning(|ids| {
        Ok(vec![GovernancePolicy {
            resource_id: ids[0].clone(),
            content: json!({"permission": [{"action": "eunomia:discover", "constraint": [only(PEER)]}]}),
            version: 1,
            updated_at: chrono::Utc::now(),
        }])
    });
    let (local, remote) = facades(tree().context().governance_repo(policies).build()).await;
    let asked = urn(ResourceKind::Dataset, 3);
    for (peer, granted) in [(PEER, true), ("did:web:other", false)] {
        let answers = (
            local.governance(&asked, peer).await,
            remote.governance(&asked, peer).await,
        );
        let found = SameAnswer::of(answers.0, answers.1).unwrap();
        assert_eq!(found.grants(Capability::Discover), granted, "{peer}");
        assert!(!found.grants(Capability::Negotiate));
    }
    // What the catalog does not hold is governed by the main catalog.
    let none = urn(ResourceKind::Dataset, 99);
    let answers = (
        local.governance(&none, PEER).await,
        remote.governance(&none, PEER).await,
    );
    let found = SameAnswer::of(answers.0, answers.1).unwrap();
    assert!(found.grants(Capability::Discover));
}
