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

//! DatasetOfferingService over mocked repositories: main catalog and data service defaults,
//! upfront document validation, and transactional UnitOfWork rollback on policy write failure.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use catalog_agent::cache::MockCatalogCacheTrait;
use catalog_agent::data::repo::odrl_offer::MockOdrlOfferRepoTrait;
use catalog_agent::data::repo::resource::MockResourceRepoTrait;
use catalog_agent::entities::dataset_offering::NewDatasetOfferingCommand;
use catalog_agent::entities::resource_kind::ResourceKind;
use catalog_agent::entities::vocab::Vocab;
use common_access::facades::auth::registry::MockRegistryFacadeTrait;
use common_dsp::eunomia::EUNOMIA_CATALOG_CONTEXT_URL;
use common_test_utils::scopes::TestUsers;
use serde_json::json;
use ymir_core::errors::{Errors, Outcome};
use ymir_data::repo::sea_orm::{UnitOfWork, UnitOfWorkFactoryTrait};

use crate::support::builders::{data_service, id, main_catalog};
use crate::support::context::TestContext;

struct SpyUnitOfWorkFactory {
    begun: Arc<AtomicUsize>,
    committed: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl UnitOfWorkFactoryTrait for SpyUnitOfWorkFactory {
    async fn begin(&self) -> Outcome<UnitOfWork> {
        self.begun.fetch_add(1, Ordering::SeqCst);
        let uow = UnitOfWork::autocommit();
        let committed = self.committed.clone();
        uow.on_commit(move || {
            committed.fetch_add(1, Ordering::SeqCst);
        });
        Ok(uow)
    }
}

fn repo() -> MockResourceRepoTrait {
    let mut repo = MockResourceRepoTrait::new();
    repo.expect_get_main().returning(|kind| {
        Ok(Some(match kind {
            ResourceKind::Catalog => main_catalog(1),
            _ => data_service(2, 1),
        }))
    });
    repo
}

/// With no catalog and no access the dataset goes to the main catalog, served by the main
/// data service.
#[tokio::test]
async fn offering_falls_back_to_the_main_resources() {
    let mut repo = repo();
    let datasets = Arc::new(std::sync::Mutex::new(Vec::new()));
    let stored = datasets.clone();
    repo.expect_insert().returning(move |r| {
        stored.lock().unwrap().push(r.clone());
        Ok(r.clone())
    });
    let looked_up = datasets.clone();
    repo.expect_get_by_id().returning(move |_, id| {
        if id.to_string() == id_of_main() {
            return Ok(Some(main_catalog(1)));
        }
        Ok(looked_up
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.id() == id)
            .cloned())
    });
    repo.expect_get_batch()
        .returning(|_, _| Ok(vec![data_service(2, 1)]));
    let begun = Arc::new(AtomicUsize::new(0));
    let committed = Arc::new(AtomicUsize::new(0));
    let ctx = TestContext::new()
        .resource_repo(repo)
        .units(SpyUnitOfWorkFactory {
            begun: begun.clone(),
            committed: committed.clone(),
        })
        .build();
    let command: NewDatasetOfferingCommand = serde_json::from_value(json!({
        "dataset": {"@context": EUNOMIA_CATALOG_CONTEXT_URL, "@type": "Dataset", "title": {"en": "Readings"}},
        "distribution": {"@context": EUNOMIA_CATALOG_CONTEXT_URL, "@type": "Distribution", "format": "http+pull"}
    }))
    .unwrap();

    let offering = ctx
        .offerings()
        .create_offering(&TestUsers::alone("ana"), &command, None)
        .await
        .unwrap();

    assert_eq!(begun.load(Ordering::SeqCst), 1);
    assert_eq!(committed.load(Ordering::SeqCst), 1);
    assert_eq!(
        offering.dataset.catalog_id().map(ToString::to_string),
        Some(id_of_main())
    );
    assert_eq!(
        offering.distribution.dataset_id(),
        Some(offering.dataset.id())
    );
    assert_eq!(
        offering
            .distribution
            .description()
            .first_iri(Vocab::DCAT_ACCESS_SERVICE),
        Some(id(ResourceKind::DataService, 2).as_str())
    );
    assert!(offering.policy.is_none());
}

/// A malformed distribution is rejected upfront before any database write or transaction opens.
#[tokio::test]
async fn invalid_distribution_writes_nothing() {
    let begun = Arc::new(AtomicUsize::new(0));
    let committed = Arc::new(AtomicUsize::new(0));
    let ctx = TestContext::new()
        .units(SpyUnitOfWorkFactory {
            begun: begun.clone(),
            committed: committed.clone(),
        })
        .build();
    let command: NewDatasetOfferingCommand = serde_json::from_value(json!({
        "dataset": {"@context": EUNOMIA_CATALOG_CONTEXT_URL, "@type": "Dataset", "title": {"en": "Readings"}},
        "distribution": {"@context": EUNOMIA_CATALOG_CONTEXT_URL, "@type": "Agent"}
    }))
    .unwrap();

    let failed = ctx
        .offerings()
        .create_offering(&TestUsers::alone("ana"), &command, None)
        .await;

    assert!(failed.is_err());
    assert_eq!(begun.load(Ordering::SeqCst), 0);
    assert_eq!(committed.load(Ordering::SeqCst), 0);
}

/// A policy write failure rolls back the unit of work without invalidating cache or syncing auth registry.
#[tokio::test]
async fn failed_policy_rolls_back_unit_of_work_without_side_effects() {
    let mut resource_repo = repo();
    let stored_resources = Arc::new(std::sync::Mutex::new(Vec::new()));
    let kept = stored_resources.clone();
    resource_repo.expect_insert().times(2).returning(move |r| {
        kept.lock().unwrap().push(r.clone());
        Ok(r.clone())
    });
    let seen = stored_resources.clone();
    resource_repo.expect_get_by_id().returning(move |_, id| {
        if id.to_string() == id_of_main() {
            return Ok(Some(main_catalog(1)));
        }
        Ok(seen.lock().unwrap().iter().find(|r| r.id() == id).cloned())
    });
    resource_repo
        .expect_get_batch()
        .returning(|_, _| Ok(vec![data_service(2, 1)]));

    let mut offer_repo = MockOdrlOfferRepoTrait::new();
    offer_repo
        .expect_get_by_entities()
        .returning(|_, _| Ok(Vec::new()));
    offer_repo
        .expect_insert()
        .times(1)
        .returning(|_, _| Err(Errors::db("offer table failure")));

    let cache = MockCatalogCacheTrait::new();
    let auth_registry = MockRegistryFacadeTrait::new();
    let begun = Arc::new(AtomicUsize::new(0));
    let committed = Arc::new(AtomicUsize::new(0));
    let ctx = TestContext::new()
        .resource_repo(resource_repo)
        .offer_repo(offer_repo)
        .cache(cache)
        .auth_registry(auth_registry)
        .units(SpyUnitOfWorkFactory {
            begun: begun.clone(),
            committed: committed.clone(),
        })
        .build();
    let command: NewDatasetOfferingCommand = serde_json::from_value(json!({
        "dataset": {"@context": EUNOMIA_CATALOG_CONTEXT_URL, "@type": "Dataset", "title": {"en": "Readings"}},
        "distribution": {"@context": EUNOMIA_CATALOG_CONTEXT_URL, "@type": "Distribution", "format": "http+pull"},
        "policy": {"description": "Allow read"}
    }))
    .unwrap();

    let err = ctx
        .offerings()
        .create_offering(&TestUsers::alone("ana"), &command, None)
        .await
        .unwrap_err();

    assert_eq!(err.info().status_code.as_u16(), 500);
    assert_eq!(begun.load(Ordering::SeqCst), 1);
    assert_eq!(committed.load(Ordering::SeqCst), 0);
}

fn id_of_main() -> String {
    id(ResourceKind::Catalog, 1)
}
