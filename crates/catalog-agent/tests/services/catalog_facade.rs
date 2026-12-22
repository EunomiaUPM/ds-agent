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

//! CatalogLocalFacade over a mocked catalog tree: what other agents may negotiate.

use catalog_agent::entities::effective_offer::EffectiveOffer;
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::facades::CatalogLocalFacade;
use common_access::facades::catalog::CatalogFacadeTrait;
use ymir_core::errors::Errors;

use crate::support::builders::{dataset, id, offer, urn};
use crate::support::tree::Tree;

/// An offer on a published dataset is handed over; one on a draft is as missing as none.
#[tokio::test]
async fn offers_on_drafts_are_not_negotiable() {
    let draft = urn(ResourceKind::Dataset, 7);
    let ctx = Tree::new()
        .with(dataset(7, 1).with_publication(true))
        .offer(1, ResourceKind::Dataset, 3, &[])
        .offer(2, ResourceKind::Dataset, 7, &[])
        .context()
        .build();
    let facade = CatalogLocalFacade::new(ctx);

    let negotiable = facade.get_offer(&offer(1, &draft).id, None).await.unwrap();
    let refused = facade.get_offer(&offer(2, &draft).id, None).await;

    assert_eq!(negotiable.entity, id(ResourceKind::Dataset, 3));
    assert!(
        matches!(refused, Err(Errors::MissingResourceError { .. })),
        "{refused:?}"
    );
    assert!(facade.get_dataset(&draft).await.unwrap().draft);
}

/// An inherited offer reaches negotiation on the dataset, under its derived id.
#[tokio::test]
async fn inherited_offers_are_negotiable_on_the_dataset() {
    let ctx = Tree::new()
        .offer(1, ResourceKind::Catalog, 5, &[])
        .context()
        .build();
    let dataset = urn(ResourceKind::Dataset, 6);
    let derived = EffectiveOffer::derived_id(&offer(1, &dataset).id, &dataset);

    let found = CatalogLocalFacade::new(ctx)
        .get_offer(&derived, Some(&dataset))
        .await
        .unwrap();

    assert_eq!(found.id, derived.to_string());
    assert_eq!(found.entity, dataset.to_string());
    assert_eq!(found.entity_type, "Dataset");
}
