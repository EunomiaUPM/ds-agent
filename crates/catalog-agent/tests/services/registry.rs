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

//! RegistryService over mocked auth facades, closure service and outbox: selective and
//! incremental dataset sync, and delivery of the projections.

use catalog_agent::data::repo::auth_outbox::MockAuthOutboxRepoTrait;
use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::auth_projection::AuthProjection;
use catalog_agent::entities::resource::CatalogResource;
use catalog_agent::services::closure::MockClosureServiceTrait;
use common_access::facades::auth::registry::MockRegistryFacadeTrait;

use crate::support::builders::{catalog, data_service, dataset, distribution};
use crate::support::context::TestContext;

/// Saving non-dataset resources skips auth entirely; saving published/drafted datasets syncs only that dataset.
#[tokio::test]
async fn sync_saved_handles_datasets_incrementally_and_skips_other_kinds() {
    let mut facade = MockRegistryFacadeTrait::new();
    facade
        .expect_upsert_datasets()
        .times(1)
        .withf(|rows| rows.len() == 1 && rows[0].id == dataset(10, 1).id().to_string())
        .returning(|_| Ok(()));
    facade
        .expect_unregister_datasets()
        .times(1)
        .withf(|ids| *ids == [dataset(10, 1).id().to_string()])
        .returning(|_| Ok(()));

    let ctx = TestContext::new()
        .closures(MockClosureServiceTrait::new())
        .auth_registry(facade)
        .build();

    ctx.registry().sync_saved(&catalog(1)).await;
    ctx.registry()
        .sync_saved(&distribution(20, 10, 2, "JSON"))
        .await;
    ctx.registry().sync_saved(&data_service(2, 1)).await;

    let published = dataset(10, 1);
    ctx.registry().sync_saved(&published).await;
    ctx.registry()
        .sync_saved(&published.with_publication(true))
        .await;
}

/// Deleting a dataset unregisters only its id, deleting a distribution does nothing, and deleting a catalog resyncs.
#[tokio::test]
async fn sync_deleted_unregisters_dataset_skips_distribution_and_resyncs_on_catalog() {
    let mut facade = MockRegistryFacadeTrait::new();
    facade
        .expect_unregister_datasets()
        .times(1)
        .withf(|ids| *ids == [dataset(10, 1).id().to_string()])
        .returning(|_| Ok(()));
    facade
        .expect_sync_datasets()
        .times(1)
        .withf(|rows| rows.is_empty())
        .returning(|_| Ok(()));

    let mut closures = MockClosureServiceTrait::new();
    closures.expect_main_catalog().times(1).returning(|_| {
        Ok((
            catalog(1),
            catalog_agent::entities::resource_set::ResourceSet::new(),
        ))
    });

    let ctx = TestContext::new()
        .closures(closures)
        .auth_registry(facade)
        .build();

    ctx.registry()
        .sync_deleted(&distribution(20, 10, 2, "JSON"))
        .await;
    ctx.registry().sync_deleted(&dataset(10, 1)).await;
    ctx.registry().sync_deleted(&catalog(1)).await;
}

/// Importing batches published datasets into one upsert and drafted datasets into one remove without loading closures.
#[tokio::test]
async fn sync_imported_batches_datasets_without_loading_main_catalog() {
    let mut facade = MockRegistryFacadeTrait::new();
    facade
        .expect_upsert_datasets()
        .times(1)
        .withf(|rows| rows.len() == 1 && rows[0].id == dataset(10, 1).id().to_string())
        .returning(|_| Ok(()));
    facade
        .expect_unregister_datasets()
        .times(1)
        .withf(|ids| *ids == [dataset(11, 1).id().to_string()])
        .returning(|_| Ok(()));

    let ctx = TestContext::new()
        .closures(MockClosureServiceTrait::new())
        .auth_registry(facade)
        .build();

    ctx.registry()
        .sync_imported(&[
            catalog(1),
            dataset(10, 1),
            dataset(11, 1).with_publication(true),
            distribution(20, 10, 2, "JSON"),
        ])
        .await;
}

/// A due projection reaches auth as the dataset's row with its requirements, then is delivered.
#[tokio::test]
async fn a_due_projection_is_delivered_with_its_requirements() {
    let mut facade = MockRegistryFacadeTrait::new();
    facade
        .expect_upsert_datasets()
        .times(1)
        .withf(|rows| rows.len() == 1 && rows[0].requirements.len() == 1)
        .returning(|_| Ok(()));
    let mut outbox = MockAuthOutboxRepoTrait::new();
    outbox
        .expect_due()
        .returning(|_, _| Ok(vec![projection(dataset(10, 1).id().as_str())]));
    outbox
        .expect_delivered()
        .times(1)
        .withf(|_, version| *version == 2)
        .returning(|_, _| Ok(()));
    let ctx = TestContext::new()
        .resource_repo(found(dataset(10, 1)))
        .auth_outbox_repo(outbox)
        .auth_registry(facade)
        .build();

    assert_eq!(ctx.registry().deliver(50).await.unwrap(), 1);
}

/// When auth refuses, the projection stays due and waits its backoff.
#[tokio::test]
async fn a_refused_projection_is_retried_later() {
    let mut facade = MockRegistryFacadeTrait::new();
    facade
        .expect_upsert_datasets()
        .returning(|_| Err(ymir_core::errors::Errors::crazy("auth down")));
    let mut outbox = MockAuthOutboxRepoTrait::new();
    outbox
        .expect_due()
        .returning(|_, _| Ok(vec![projection(dataset(10, 1).id().as_str())]));
    outbox
        .expect_failed()
        .times(1)
        .withf(|_, version, next| *version == 2 && *next > chrono::Utc::now())
        .returning(|_, _, _| Ok(()));
    let ctx = TestContext::new()
        .resource_repo(found(dataset(10, 1)))
        .auth_outbox_repo(outbox)
        .auth_registry(facade)
        .build();

    assert_eq!(ctx.registry().deliver(50).await.unwrap(), 1);
}

fn projection(resource: &str) -> AuthProjection {
    AuthProjection {
        resource_id: resource.to_string(),
        requirements: vec!["MembershipCredential".into()],
        version: 2,
        attempts: 0,
        next_attempt_at: chrono::Utc::now(),
        sent_at: None,
    }
}

fn found(resource: CatalogResource) -> MockResourceRepoTrait {
    let mut repo = MockResourceRepoTrait::new();
    repo.expect_get_by_id()
        .returning(move |_, _| Ok(Some(resource.clone())));
    repo
}
