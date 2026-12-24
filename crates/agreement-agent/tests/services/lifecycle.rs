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

//! The agreement lifecycle in AgreementService: activation window, final states and notices,
//! with mocked repository and notices.

use std::sync::Arc;

use agreement_agent::data::repo::agreement::MockAgreementRepoTrait;
use agreement_agent::data::sea_orm::orm::agreement::AgreementTransition;
use agreement_agent::entities::agreement::EditAgreementDto;
use agreement_api::{AgreementState, MockAgreementNoticesTrait};
use chrono::TimeDelta;
use common_test_utils::scopes::TestUsers;
use common_validation::Violations;
use policy_core::MockPolicyCompilerTrait;
use urn::Urn;

use crate::support::context::TestContext;
use crate::support::fixtures::{TENANT, row, urn};

fn id() -> Urn {
    urn(1).parse().unwrap()
}

fn edit(state: AgreementState) -> EditAgreementDto {
    EditAgreementDto {
        state,
        reason: None,
        materialize_policy_group: true,
    }
}

/// A repository whose transition applies the requested state to the stored row.
fn applying_repo() -> MockAgreementRepoTrait {
    let mut repo = MockAgreementRepoTrait::new();
    repo.expect_get_agreement_by_id()
        .returning(|_, _| Ok(Some(row(&urn(1), AgreementState::Requested))));
    repo.expect_transition().returning(|_, _, t| {
        let mut model = row(&urn(1), t.target());
        if let AgreementTransition::Activate {
            signed_at,
            valid_until,
            ..
        } = t
        {
            model.signed_at = Some((*signed_at).into());
            model.valid_until = Some((*valid_until).into());
        }
        Ok(model)
    });
    repo
}

/// A policy that does not compile leaves the default window, and activation tells no one.
#[tokio::test]
async fn activation_takes_the_default_window() {
    let mut repo = MockAgreementRepoTrait::new();
    repo.expect_get_agreement_by_id()
        .returning(|_, _| Ok(Some(row(&urn(1), AgreementState::Requested))));
    repo.expect_transition()
        .withf(|_, _, t| match t {
            AgreementTransition::Activate {
                signed_at,
                valid_until,
                ..
            } => *valid_until - *signed_at == TimeDelta::days(180),
            _ => false,
        })
        .returning(|_, _, _| Ok(row(&urn(1), AgreementState::Active)));
    let mut compiler = MockPolicyCompilerTrait::new();
    compiler
        .expect_vocabulary_version()
        .returning(|| "2026.1".into());
    compiler
        .expect_compile_contract()
        .times(1)
        .returning(|_| Err(Violations::default()));
    let service = TestContext::new()
        .agreement_repo(repo)
        .compiler(Arc::new(compiler))
        .service();

    let view = service
        .edit(
            &TestUsers::alone(TENANT),
            &id(),
            &edit(AgreementState::Active),
        )
        .await
        .unwrap();
    assert_eq!(view.inner.state, AgreementState::Active);
}

/// Ending an agreement publishes the final state to every replica.
#[tokio::test]
async fn revocation_is_published() {
    let mut notices = MockAgreementNoticesTrait::new();
    notices
        .expect_publish()
        .withf(|change| change.agreement_id == urn(1) && change.state == AgreementState::Revoked)
        .times(1)
        .returning(|_| ());
    let service = TestContext::new()
        .agreement_repo(applying_repo())
        .notices(notices)
        .service();

    service
        .edit(
            &TestUsers::alone(TENANT),
            &id(),
            &edit(AgreementState::Revoked),
        )
        .await
        .unwrap();
}

/// The reason defaults to the state's name.
#[tokio::test]
async fn ending_without_reason_records_the_state() {
    let mut repo = MockAgreementRepoTrait::new();
    repo.expect_transition()
        .withf(
            |_, _, t| matches!(t, AgreementTransition::End { reason, .. } if reason == "FULFILLED"),
        )
        .returning(|_, _, _| Ok(row(&urn(1), AgreementState::Fulfilled)));
    let mut notices = MockAgreementNoticesTrait::new();
    notices.expect_publish().returning(|_| ());
    let service = TestContext::new()
        .agreement_repo(repo)
        .notices(notices)
        .service();

    service
        .edit(
            &TestUsers::alone(TENANT),
            &id(),
            &edit(AgreementState::Fulfilled),
        )
        .await
        .unwrap();
}

/// Expiring due agreements notifies each one of them.
#[tokio::test]
async fn expired_agreements_are_each_published() {
    let mut repo = MockAgreementRepoTrait::new();
    repo.expect_expire_due().returning(|_, _| {
        Ok(vec![
            row(&urn(1), AgreementState::Expired),
            row(&urn(2), AgreementState::Expired),
        ])
    });
    let mut notices = MockAgreementNoticesTrait::new();
    notices
        .expect_publish()
        .withf(|change| change.state == AgreementState::Expired)
        .times(2)
        .returning(|_| ());
    let service = TestContext::new()
        .agreement_repo(repo)
        .notices(notices)
        .service();

    assert_eq!(
        service.expire_due(chrono::Utc::now(), 100).await.unwrap(),
        2
    );
}

/// Activating an agreement persists its `CompiledPolicyGroup` and revoking it updates group status.
#[tokio::test]
async fn activation_persists_compiled_policy_group_and_revocation_updates_status() {
    use agreement_agent::facades::AgreementLocalFacade;
    use agreement_api::AgreementFacadeTrait;
    use policy_spi::compiled::{CompiledPolicy, CustomEnginePlan};
    use policy_spi::entities::{ContextPart, PolicyGroupStatus};
    use policy_spi::odrl::PolicyKind;
    use serde_json::json;

    use crate::support::fixtures::with_content;

    let agreement_urn = id();
    let content = json!({
        "permission": [{ "action": "use" }]
    });
    let mut repo = MockAgreementRepoTrait::new();
    let content_copy = content.clone();
    repo.expect_get_agreement_by_id().returning(move |_, _| {
        Ok(Some(with_content(
            row(&urn(1), AgreementState::Requested),
            content_copy.clone(),
        )))
    });
    let content_copy = content.clone();
    repo.expect_transition().returning(move |_, _, t| {
        let mut model = with_content(row(&urn(1), t.target()), content_copy.clone());
        if let AgreementTransition::Activate {
            signed_at,
            valid_until,
            ..
        } = t
        {
            model.signed_at = Some((*signed_at).into());
            model.valid_until = Some((*valid_until).into());
        }
        Ok(model)
    });

    let mut compiler = MockPolicyCompilerTrait::new();
    compiler
        .expect_vocabulary_version()
        .returning(|| "2026.1".into());
    compiler.expect_compile_contract().times(1).returning(|p| {
        Ok(CompiledPolicy::for_engine(CustomEnginePlan {
            id: p.id.clone().unwrap_or_default(),
            engine: "eunomia-odrl/v1".into(),
            kind: PolicyKind::Agreement,
            per_access: true,
            required_parts: vec![ContextPart::Usage],
            state_keys: vec!["uses".into()],
            usage_limit: Some(7),
            fixed_valid_until: None,
            commitments: Vec::new(),
            payload: json!({"compiled": true}),
        }))
    });

    let mut notices = MockAgreementNoticesTrait::new();
    notices.expect_publish().returning(|_| ());

    let ctx = TestContext::new()
        .agreement_repo(repo)
        .compiler(Arc::new(compiler))
        .notices(notices);
    let group_store = ctx.group_store();
    let service = ctx.service();

    service
        .edit(
            &TestUsers::alone(TENANT),
            &agreement_urn,
            &edit(AgreementState::Active),
        )
        .await
        .unwrap();

    let group_id = format!("agreement:{agreement_urn}");
    let stored = group_store.get_group(&group_id).await.unwrap().unwrap();
    assert_eq!(stored.status, PolicyGroupStatus::Active);
    assert_eq!(stored.usage_limit(), Some(7));
    assert_eq!(stored.current_uses(), 0);
    assert_eq!(stored.assignee.as_deref(), Some("did:web:consumer"));

    // Exposed over AgreementFacadeTrait without re-parsing ODRL.
    let facade = AgreementLocalFacade::new(service.clone());
    let via_facade = facade.get_compiled_group(&agreement_urn).await.unwrap();
    assert!(via_facade.is_some());

    // Revoking updates compiled_policy_groups status in lockstep.
    service
        .edit(
            &TestUsers::alone(TENANT),
            &agreement_urn,
            &edit(AgreementState::Revoked),
        )
        .await
        .unwrap();
    let after_revoke = group_store.get_group(&group_id).await.unwrap().unwrap();
    assert_eq!(after_revoke.status, PolicyGroupStatus::Revoked);
}

/// Consumer-side activation skips persisting a local `CompiledPolicyGroup` row so dead `uses: 0`
/// counters are never stored outside the provider's PEP.
#[tokio::test]
async fn consumer_activation_skips_compiled_policy_group_materialization() {
    use policy_spi::compiled::{CompiledPolicy, CustomEnginePlan};
    use policy_spi::entities::ContextPart;
    use policy_spi::odrl::PolicyKind;
    use serde_json::json;

    use crate::support::fixtures::with_content;

    let agreement_urn = id();
    let content = json!({
        "permission": [{ "action": "use" }]
    });
    let mut repo = MockAgreementRepoTrait::new();
    let content_copy = content.clone();
    repo.expect_get_agreement_by_id().returning(move |_, _| {
        Ok(Some(with_content(
            row(&urn(1), AgreementState::Requested),
            content_copy.clone(),
        )))
    });
    let content_copy = content.clone();
    repo.expect_transition()
        .returning(move |_, _, t| Ok(with_content(row(&urn(1), t.target()), content_copy.clone())));

    let mut compiler = MockPolicyCompilerTrait::new();
    compiler
        .expect_vocabulary_version()
        .returning(|| "2026.1".into());
    compiler.expect_compile_contract().times(1).returning(|p| {
        Ok(CompiledPolicy::for_engine(CustomEnginePlan {
            id: p.id.clone().unwrap_or_default(),
            engine: "eunomia-odrl/v1".into(),
            kind: PolicyKind::Agreement,
            per_access: true,
            required_parts: vec![ContextPart::Usage],
            state_keys: vec!["uses".into()],
            usage_limit: Some(5),
            fixed_valid_until: None,
            commitments: Vec::new(),
            payload: json!({"compiled": true}),
        }))
    });

    let ctx = TestContext::new()
        .agreement_repo(repo)
        .compiler(Arc::new(compiler));
    let group_store = ctx.group_store();
    let service = ctx.service();

    let consumer_activate = EditAgreementDto {
        state: AgreementState::Active,
        reason: None,
        materialize_policy_group: false,
    };
    let view = service
        .edit(
            &TestUsers::alone(TENANT),
            &agreement_urn,
            &consumer_activate,
        )
        .await
        .unwrap();
    assert_eq!(view.inner.state, AgreementState::Active);

    let group_id = format!("agreement:{agreement_urn}");
    assert!(group_store.get_group(&group_id).await.unwrap().is_none());
}
