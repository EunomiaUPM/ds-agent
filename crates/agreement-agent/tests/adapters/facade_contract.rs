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

//! AgreementFacadeTrait: the facade of the agreements' process and the one over their API answer
//! alike, against the real routes behind the management door.

use std::sync::{Arc, Mutex};

use agreement_agent::AgreementErrors;
use agreement_agent::data::repo::agreement::MockAgreementRepoTrait;
use agreement_agent::data::sea_orm::orm::agreement::AgreementTransition;
use agreement_agent::facades::AgreementLocalFacade;
use agreement_agent::http::agreement::AgreementsRouter;
use agreement_agent::services::agreement::AgreementServiceTrait;
use agreement_api::{
    AgreementFacadeTrait, AgreementRemoteFacade, AgreementState, NoAgreementNotices,
};
use chrono::{TimeDelta, Utc};
use common_dsp::routes::negotiation;
use common_test_utils::contract::{SameAnswer, ServedAgent};
use policy_api::entities::{
    CompiledPolicyGroup, NewCompiledPolicyGroup, PolicyFamily, PolicyGroupStatus,
};
use serde_json::json;
use urn::Urn;
use ymir_core::errors::Errors;

use crate::support::context::TestContext;
use crate::support::fixtures::{row, urn};

type Ends = Arc<Mutex<Vec<(AgreementState, String)>>>;

fn id(n: u32) -> Urn {
    urn(n).parse().unwrap()
}

/// Agreements 1 (holds), 2 (not signed), 3 (past its window) and 4 (revoked).
fn stored(ends: &Ends) -> MockAgreementRepoTrait {
    let mut repo = MockAgreementRepoTrait::new();
    repo.expect_get_agreement_by_id().returning(|_, asked| {
        let (state, hours) = match asked.to_string() {
            a if a == urn(1) => (AgreementState::Active, 1),
            a if a == urn(2) => (AgreementState::Requested, 1),
            a if a == urn(3) => (AgreementState::Active, -1),
            a if a == urn(4) => (AgreementState::Revoked, 1),
            _ => return Ok(None),
        };
        let mut found = row(asked.as_ref(), state);
        found.signed_at = Some((Utc::now() - TimeDelta::hours(2)).into());
        found.valid_until = Some((Utc::now() + TimeDelta::hours(hours)).into());
        Ok(Some(found))
    });
    let ends = ends.clone();
    repo.expect_transition().returning(move |_, asked, t| {
        if let (AgreementTransition::End { state, reason, .. }, true) =
            (t, asked.to_string() == urn(1))
        {
            ends.lock().unwrap().push((*state, reason.clone()));
        }
        match asked.to_string() {
            a if a == urn(4) => Err(Errors::invalid_transition("REVOKED", t.target().as_str())),
            a if a == urn(9) => Err(Errors::missing_resource(a, "agreement not found")),
            a => Ok(row(&a, t.target())),
        }
    });
    repo
}

async fn facades(
    service: Arc<dyn AgreementServiceTrait>,
) -> (AgreementLocalFacade, AgreementRemoteFacade) {
    let routes = axum::Router::new().nest(
        negotiation::agreements::PREFIX,
        AgreementsRouter::new(service.clone()).router(),
    );
    let routes = ServedAgent::guarded(routes);
    let served = ServedAgent::serve("/api/v1/negotiation-agent", routes).await;
    let remote = AgreementRemoteFacade::new(&served.address, served.vault);
    (AgreementLocalFacade::new(service), remote)
}

fn context(ends: &Ends) -> TestContext {
    TestContext::new()
        .agreement_repo(stored(ends))
        .notices(NoAgreementNotices)
}

/// An agreement is handed over only while it holds; the rest say why alike.
#[tokio::test]
async fn an_agreement_is_read_alike() {
    let (local, remote) = facades(context(&Ends::default()).service()).await;
    let answers = (
        local.get_agreement(&id(1)).await,
        remote.get_agreement(&id(1)).await,
    );
    let held = answers.0.unwrap();
    let there = answers.1.unwrap();
    assert_eq!(held.odrl.id, id(1));
    assert_eq!(held.odrl, there.odrl);
    assert!(held.signed_at.is_some() && there.signed_at.is_some());
    assert!(held.valid_until.is_some() && there.valid_until.is_some());

    for n in 2..=4 {
        let refused = SameAnswer::of(
            local.get_agreement(&id(n)).await,
            remote.get_agreement(&id(n)).await,
        );
        assert_eq!(refused.unwrap_err().info().status_code.as_u16(), 400);
    }
    let missing = SameAnswer::of(
        local.get_agreement(&id(9)).await,
        remote.get_agreement(&id(9)).await,
    );
    assert!(matches!(missing, Err(Errors::MissingResourceError { .. })));
}

/// The compiled policies travel whole; an agreement without them has none.
#[tokio::test]
async fn compiled_policies_are_read_alike() {
    let ctx = context(&Ends::default());
    let group = NewCompiledPolicyGroup {
        group_id: CompiledPolicyGroup::agreement_group_id(&urn(1)),
        family: PolicyFamily::Contract,
        status: PolicyGroupStatus::Active,
        assigner: Some("did:web:provider".into()),
        assignee: Some("did:web:consumer".into()),
        signed_at: Some(Utc::now()),
        valid_from: None,
        valid_until: None,
        runtime_state: json!({"uses": 3, "limit": 7}),
        policies: Vec::new(),
    };
    ctx.group_store().put_group(&group).await.unwrap();
    let (local, remote) = facades(ctx.service()).await;
    for (n, some) in [(1, true), (2, false), (9, false)] {
        let found = SameAnswer::of(
            local.get_compiled_group(&id(n)).await,
            remote.get_compiled_group(&id(n)).await,
        );
        assert_eq!(found.unwrap().is_some(), some, "agreement {n}");
    }
}

/// Uses that ran out end the agreement with the same state and reason.
#[tokio::test]
async fn an_agreement_is_fulfilled_alike() {
    let ends = Ends::default();
    let (local, remote) = facades(context(&ends).service()).await;
    local.fulfill_agreement(&id(1)).await.unwrap();
    remote.fulfill_agreement(&id(1)).await.unwrap();
    let kept = std::mem::take(&mut *ends.lock().unwrap());
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0], kept[1]);
    assert_eq!(kept[0].0, AgreementState::Fulfilled);

    for n in [4, 9] {
        let refused = SameAnswer::of(
            local.fulfill_agreement(&id(n)).await,
            remote.fulfill_agreement(&id(n)).await,
        );
        assert!(refused.is_err());
    }
}
