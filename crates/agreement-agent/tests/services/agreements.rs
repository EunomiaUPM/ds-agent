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

//! AgreementService and its local facade with a mocked repository: tenant isolation, role
//! checks and which agreements are handed over.

use crate::support::context::TestContext;
use crate::support::fixtures::row;
use agreement_agent::data::repo::agreement::{AgreementRepoErrors, MockAgreementRepoTrait};
use agreement_agent::data::sea_orm::orm::agreement::Model as AgreementModel;
use agreement_agent::entities::agreement::{
    EditAgreementDto, NewAgreementDto, PublishAgreementDto,
};
use agreement_agent::entities::filters::AgreementFilter;
use agreement_agent::facades::AgreementLocalFacade;
use agreement_agent::services::agreement::AgreementServiceTrait;
use common::facades::agreement::{AgreementFacadeTrait, AgreementState};
use common::test_utils::scopes::TestUsers;
use std::str::FromStr;
use std::sync::Arc;
use urn::Urn;
use ymir_core::errors::RepoIntoErrors;
use ymir_data::batch_requests::BatchRequests;
use ymir_data::query::{Page, Sort};
use ymir_oauth::OwnerScope;

fn test_urn(n: u32) -> Urn {
    Urn::from_str(&format!(
        "urn:uuid:44444444-4444-4444-4444-4444444444{n:02}"
    ))
    .unwrap()
}

fn make_agreement_model(id: &Urn, tenant_id: &str) -> AgreementModel {
    let mut model = row(id.as_ref(), AgreementState::Requested);
    model.user_id = tenant_id.to_string();
    model
}

fn make_service(agreement_repo: MockAgreementRepoTrait) -> Arc<dyn AgreementServiceTrait> {
    TestContext::new().agreement_repo(agreement_repo).service()
}

/// Reading a record of another tenant is not found: the lookup only searches the
/// caller's tenant.
#[tokio::test]
async fn get_one_foreign_tenant_returns_not_found() {
    let mut agreement_repo = MockAgreementRepoTrait::new();
    let id = test_urn(1);
    agreement_repo
        .expect_get_agreement_by_id()
        .withf(move |scope, aid| {
            *scope == OwnerScope::seeing(&TestUsers::alone("tenant-2")) && aid == &test_urn(1)
        })
        .returning(|_, _| Ok(None));

    let svc = make_service(agreement_repo);
    assert!(
        svc.get_one(&TestUsers::user("tenant-2", "/admin/tenant-2"), &id)
            .await
            .is_err()
    );
}

/// Narrowing a listing to another user stays within what the caller sees.
#[tokio::test]
async fn get_all_of_another_user_stays_within_what_the_caller_sees() {
    let mut repo = MockAgreementRepoTrait::new();
    repo.expect_get_all_agreements()
        .withf(|scope, f, _, _| {
            *scope == OwnerScope::seeing(&TestUsers::alone("tenant-1"))
                && f.user_id.as_deref() == Some("tenant-foreign")
        })
        .returning(|_, _, _, _| Ok((vec![], Some(0))));
    let svc = make_service(repo);

    let filter = AgreementFilter {
        user_id: Some("tenant-foreign".to_string()),
        ..Default::default()
    };

    let result = svc
        .get_all(
            &TestUsers::user("tenant-1", "/admin/tenant-1"),
            &filter,
            &Page::default(),
            &Sort::default(),
        )
        .await;
    assert!(result.unwrap().items.is_empty());
}

/// Editing a record of another tenant is not found and changes nothing.
#[tokio::test]
async fn edit_foreign_tenant_returns_not_found_without_mutating() {
    let mut agreement_repo = MockAgreementRepoTrait::new();
    let id = test_urn(1);
    agreement_repo
        .expect_transition()
        .withf(move |scope, aid, _| {
            *scope == OwnerScope::acting(&TestUsers::alone("tenant-2")) && aid == &test_urn(1)
        })
        .returning(|_, _, _| Err(AgreementRepoErrors::AgreementNotFound.into_errors()));

    let svc = make_service(agreement_repo);
    let cmd = EditAgreementDto {
        state: AgreementState::Revoked,
        reason: None,
        materialize_policy_group: true,
    };
    assert!(
        svc.edit(&TestUsers::user("tenant-2", "/admin/tenant-2"), &id, &cmd)
            .await
            .is_err()
    );
}

/// Publishing sets the flag within the caller's scope and returns the updated agreement.
#[tokio::test]
async fn publish_sets_the_flag_within_the_caller_scope() {
    let mut agreement_repo = MockAgreementRepoTrait::new();
    agreement_repo
        .expect_set_published()
        .withf(|scope, aid, published| {
            *scope == OwnerScope::acting(&TestUsers::alone("tenant-1"))
                && aid == &test_urn(1)
                && *published
        })
        .returning(|_, id, published| {
            let mut model = make_agreement_model(id, "tenant-1");
            model.published = published;
            Ok(model)
        });

    let svc = make_service(agreement_repo);
    let view = svc
        .publish(
            &TestUsers::alone("tenant-1"),
            &test_urn(1),
            &PublishAgreementDto { published: true },
        )
        .await
        .unwrap();
    assert!(view.inner.published);
}

/// Deleting a record of another tenant is not found.
#[tokio::test]
async fn delete_foreign_tenant_returns_not_found() {
    let mut agreement_repo = MockAgreementRepoTrait::new();
    let id = test_urn(1);
    agreement_repo
        .expect_delete_agreement()
        .withf(move |scope, aid| {
            *scope == OwnerScope::acting(&TestUsers::alone("tenant-2")) && aid == &test_urn(1)
        })
        .returning(|_, _| Err(AgreementRepoErrors::AgreementNotFound.into_errors()));

    let svc = make_service(agreement_repo);
    assert!(
        svc.delete(&TestUsers::user("tenant-2", "/admin/tenant-2"), &id)
            .await
            .is_err()
    );
}

/// A batch read only returns records of the caller's tenant.
#[tokio::test]
async fn batch_filters_out_foreign_tenant_records() {
    let mut agreement_repo = MockAgreementRepoTrait::new();
    let id = test_urn(1);
    agreement_repo
        .expect_get_batch_agreements()
        .withf(move |scope, ids| {
            *scope == OwnerScope::seeing(&TestUsers::alone("tenant-2")) && *ids == [test_urn(1)]
        })
        .returning(|_, _| Ok(vec![]));

    let svc = make_service(agreement_repo);
    let views = svc
        .batch(
            &TestUsers::user("tenant-2", "/admin/tenant-2"),
            &BatchRequests { ids: vec![id] },
        )
        .await
        .unwrap();
    assert!(views.is_empty());
}

/// A non-admin always creates in its own tenant, whatever the DTO says.
#[tokio::test]
async fn create_forces_caller_tenant_for_non_admin() {
    let mut agreement_repo = MockAgreementRepoTrait::new();
    let id = test_urn(1);
    let id_clone = id.clone();
    agreement_repo
        .expect_create_agreement()
        .withf(|model| model.owner == TestUsers::owner("tenant-2"))
        .returning(move |model| Ok(make_agreement_model(&id_clone, &model.owner.user_id)));

    let svc = make_service(agreement_repo);
    let cmd = NewAgreementDto {
        id: Some(id),
        visibility: None,
        owner: Some(TestUsers::owner("tenant-1")),
        negotiation_agent_process_id: test_urn(9),
        negotiation_agent_message_id: test_urn(8),
        consumer_participant_id: "urn:uuid:consumer-1".to_string(),
        provider_participant_id: "urn:uuid:provider-1".to_string(),
        agreement_content: serde_json::json!({}),
        target: test_urn(7),
    };
    let view = svc
        .create(&TestUsers::user("tenant-2", "/admin/tenant-2"), &cmd)
        .await
        .unwrap();
    assert_eq!(view.inner.user_id, "tenant-2");
}

/// The local facade rejects agreements that are not ACTIVE and hands over ACTIVE ones.
#[tokio::test]
async fn local_facade_rejects_unfinalized_agreement_and_accepts_active() {
    let id = test_urn(11);
    let id_unfinalized = id.clone();
    let mut repo_unfinalized = MockAgreementRepoTrait::new();
    repo_unfinalized
        .expect_get_agreement_by_id()
        .returning(move |_, _| {
            let mut m = make_agreement_model(&id_unfinalized, "tenant-1");
            m.state = AgreementState::Requested;
            Ok(Some(m))
        });
    let facade = AgreementLocalFacade::new(make_service(repo_unfinalized));
    let err = facade.get_agreement(&id).await.unwrap_err();
    assert_eq!(err.info().status_code.as_u16(), 400);

    let id_active = id.clone();
    let mut repo_active = MockAgreementRepoTrait::new();
    repo_active
        .expect_get_agreement_by_id()
        .returning(move |_, _| {
            let mut m = make_agreement_model(&id_active, "tenant-1");
            m.state = AgreementState::Active;
            Ok(Some(m))
        });
    let facade = AgreementLocalFacade::new(make_service(repo_active));
    let held = facade.get_agreement(&id).await.unwrap();
    assert_eq!(held.odrl.id, id);
}
