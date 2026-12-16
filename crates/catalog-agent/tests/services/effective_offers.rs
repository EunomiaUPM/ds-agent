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

//! EffectiveOffersService over a mocked catalog tree: what a peer may name in its request.

use catalog_agent::entities::effective_offer::EffectiveOffer;
use catalog_agent::entities::resource_kind::ResourceKind;
use serde_json::json;
use ymir_core::errors::Errors;

use crate::support::builders::{dataset, offer, urn};
use crate::support::tree::{only, Tree};

/// Main catalog 1 publishes offer 1 for every dataset; catalog 5 adds a clause.
fn tree() -> Tree {
    Tree::new()
        .offer(1, ResourceKind::Catalog, 1, &[])
        .offer(2, ResourceKind::Dataset, 3, &[])
        .clauses(5, json!({"constraint": [only("did:web:lab")]}))
}

fn inherited_by(n: u32) -> urn::Urn {
    let on_main = offer(1, &urn(ResourceKind::Catalog, 1)).id;
    EffectiveOffer::derived_id(&on_main, &urn(ResourceKind::Dataset, n))
}

/// An inherited offer is found by its derived id, with the dataset named or not.
#[tokio::test]
async fn inherited_offer_resolves_by_its_derived_id() {
    let ctx = tree().context().build();
    let dataset = urn(ResourceKind::Dataset, 6);

    let hinted = ctx
        .effective_offers()
        .published(&inherited_by(6), Some(&dataset))
        .await
        .unwrap();
    let unhinted = ctx
        .effective_offers()
        .published(&inherited_by(6), None)
        .await
        .unwrap();

    assert_eq!(hinted.offer.id, inherited_by(6));
    assert_eq!(hinted.offer.entity, dataset);
    assert_eq!(hinted.inherited_from, Some(urn(ResourceKind::Catalog, 1)));
    assert_eq!(
        hinted.offer.odrl_offer["permission"][0]["constraint"],
        json!([only("did:web:lab")])
    );
    assert_eq!(hinted.offer.odrl_offer, unhinted.offer.odrl_offer);
}

/// The offer written on the catalog is not negotiable itself, nor is another dataset's.
#[tokio::test]
async fn only_what_the_dataset_publishes_is_found() {
    let ctx = tree().context().build();
    let on_main = offer(1, &urn(ResourceKind::Catalog, 1)).id;
    let dataset = urn(ResourceKind::Dataset, 6);

    for (id, hint) in [
        (on_main.clone(), None),
        (on_main, Some(&dataset)),
        (inherited_by(3), Some(&dataset)),
    ] {
        let refused = ctx.effective_offers().published(&id, hint).await;
        assert!(
            matches!(refused, Err(Errors::MissingResourceError { .. })),
            "{refused:?}"
        );
    }
}

/// A draft dataset publishes neither its own offers nor the inherited.
#[tokio::test]
async fn drafts_publish_no_offer() {
    let ctx = tree()
        .with(dataset(3, 1).with_publication(true))
        .context()
        .build();
    let draft = urn(ResourceKind::Dataset, 3);
    let own = offer(2, &draft).id;

    for id in [own, inherited_by(3)] {
        let refused = ctx.effective_offers().published(&id, Some(&draft)).await;
        assert!(
            matches!(refused, Err(Errors::MissingResourceError { .. })),
            "{refused:?}"
        );
    }
}
