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

use agreement_agent::data::repo::agreement::MockAgreementRepoTrait;
use agreement_agent::data::sea_orm::orm::agreement::AgreementTransition;
use agreement_agent::entities::agreement::EditAgreementDto;
use chrono::TimeDelta;
use common::facades::agreement::notices::MockAgreementNoticesTrait;
use common::facades::agreement::AgreementState;
use common::test_utils::scopes::TestUsers;
use urn::Urn;

use crate::support::context::TestContext;
use crate::support::fixtures::{row, urn, TENANT};

fn id() -> Urn {
    urn(1).parse().unwrap()
}

fn edit(state: AgreementState) -> EditAgreementDto {
    EditAgreementDto {
        state,
        reason: None,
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

/// Without a compiled policy, activation fixes the default window and tells no one.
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
    let service = TestContext::new().agreement_repo(repo).service();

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
