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

//! `DataAccessGate`: data requests decided at `DataAccess` over `TransferPolicyPortTrait`,
//! `InMemoryPolicyGroupStore` (`runtime_state`), demand-driven credentials PIP, and cascading TTL.

use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use dataplane::proxy::{
    Admission, DataAccessGate, Denial, MockTransferPolicyPortTrait, ResolvedTransferPolicies,
};
use policy_core::CredentialSource;
use policy_spi::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, ContextPart, HeldCredentials, NewCompiledPolicyGroup,
    PolicyFamily, PolicyGroupStatus, VerifiedCredential,
};
use policy_spi::odrl::{OdrlConstraint, OdrlPolicy};
use policy_spi::services::credentials::MockPeerCredentialsTrait;
use policy_spi::services::group_store::PolicyGroupStoreTrait;
use policy_store::InMemoryPolicyGroupStore;
use urn::Urn;
use ymir_core::errors::Errors;

use crate::support::gates::{frozen, gate_holding, gate_over, gate_with_window};

const AGREEMENT_ID: &str = "urn:agreement:gold";

fn tp() -> Urn {
    Urn::from_str("urn:transfer-process:gate-1").unwrap()
}

fn group_id() -> String {
    CompiledPolicyGroup::agreement_group_id(AGREEMENT_ID)
}

async fn current_uses(store: &InMemoryPolicyGroupStore) -> u64 {
    store
        .get_group(&group_id())
        .await
        .unwrap()
        .expect("group exists")
        .current_uses()
}

/// A gate over an agreement allowing up to `limit` uses.
fn gate(limit: u64) -> (DataAccessGate, Arc<InMemoryPolicyGroupStore>) {
    let (gate, store, _) = gate_until(limit, None);
    (gate, store)
}

/// The same gate over an agreement held until `valid_until`, counting its loads.
fn gate_until(
    limit: u64,
    valid_until: Option<DateTime<Utc>>,
) -> (
    DataAccessGate,
    Arc<InMemoryPolicyGroupStore>,
    Arc<AtomicUsize>,
) {
    gate_with_window(
        vec![
            OdrlConstraint::atomic("odrl:count", "odrl:lteq", limit),
            OdrlConstraint::atomic("eunomia:agreementActive", "odrl:eq", true),
        ],
        None,
        valid_until,
    )
}

/// An access within the uses is admitted and takes one in `runtime_state`.
#[tokio::test]
async fn access_within_the_uses_reserves_one() {
    let (gate, store) = gate(10);
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert!(matches!(admission, Admission::Admitted(Some(_))));
    assert_eq!(current_uses(&store).await, 1);
}

/// Once the uses run out the agreement is exhausted, not merely denied.
#[tokio::test]
async fn the_use_past_the_limit_is_exhausted() {
    let (gate, store) = gate(2);
    for _ in 0..2 {
        let admitted = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
        assert!(matches!(admitted, Admission::Admitted(Some(_))));
    }
    assert_eq!(
        store.get_group(&group_id()).await.unwrap().unwrap().status,
        PolicyGroupStatus::Fulfilled
    );
    let third = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert_eq!(
        third,
        Admission::Exhausted {
            agreement_id: AGREEMENT_ID.into()
        }
    );
}

/// 1-based ODRL 2.2 semantics: `count lteq 4` serves 4 uses and `count lt 4` serves 3 uses.
#[tokio::test]
async fn count_is_one_based_for_lteq_and_lt() {
    let (lteq_gate, lteq_store) = gate_over(vec![OdrlConstraint::atomic(
        "odrl:count",
        "odrl:lteq",
        4_u64,
    )]);
    for _ in 0..4 {
        let admitted = lteq_gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
        assert!(matches!(admitted, Admission::Admitted(Some(_))));
    }
    assert_eq!(current_uses(&lteq_store).await, 4);
    assert!(matches!(
        lteq_gate.admit(DataAccessGate::HTTP_PULL, &tp()).await,
        Admission::Exhausted { .. }
    ));

    let (lt_gate, lt_store) =
        gate_over(vec![OdrlConstraint::atomic("odrl:count", "odrl:lt", 4_u64)]);
    for _ in 0..3 {
        let admitted = lt_gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
        assert!(matches!(admitted, Admission::Admitted(Some(_))));
    }
    assert_eq!(current_uses(&lt_store).await, 3);
    assert!(matches!(
        lt_gate.admit(DataAccessGate::HTTP_PULL, &tp()).await,
        Admission::Exhausted { .. }
    ));
}

/// A use that was not served goes back to the agreement, reopening `FULFILLED -> ACTIVE` when needed.
#[tokio::test]
async fn a_refund_gives_the_use_back_and_reopens_fulfilled_group() {
    let (gate, store) = gate(2);
    let _ = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    let Admission::Admitted(Some(second_res)) = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await
    else {
        panic!("second use admitted");
    };
    assert_eq!(
        store.get_group(&group_id()).await.unwrap().unwrap().status,
        PolicyGroupStatus::Fulfilled
    );

    gate.refund(second_res).await;
    let after_refund = store.get_group(&group_id()).await.unwrap().unwrap();
    assert_eq!(after_refund.current_uses(), 1);
    assert_eq!(after_refund.status, PolicyGroupStatus::Active);

    let re_admitted = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert!(matches!(re_admitted, Admission::Admitted(Some(_))));
}

/// An agreement the control plane cannot hand over denies.
#[tokio::test]
async fn an_unloadable_agreement_denies() {
    let mut port = MockTransferPolicyPortTrait::new();
    port.expect_resolve_group()
        .returning(|_| Err(Errors::crazy("agreement is not finalized")));
    let gate = DataAccessGate::new(
        Arc::new(port),
        frozen().pdp.clone(),
        CredentialSource::default(),
    );
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert_eq!(admission, Admission::Denied(Denial::AgreementNotLoaded));
}

/// An agreement past its `valid_until` denies without reserving uses.
#[tokio::test]
async fn an_agreement_past_its_window_denies() {
    let (gate, store, _) = gate_until(10, Some(Utc::now() - TimeDelta::minutes(1)));
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert_eq!(admission, Admission::Denied(Denial::AgreementInactive));
    assert_eq!(current_uses(&store).await, 0);
}

/// Forgetting an agreement makes the next request load it again.
#[tokio::test]
async fn forgetting_an_agreement_reloads_it() {
    let (gate, _, loads) = gate_until(10, None);
    gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    gate.forget_agreement(AGREEMENT_ID);
    gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert_eq!(loads.load(Ordering::SeqCst), 2);
}

/// The participant of a data request is who signed the agreement as its consumer.
#[tokio::test]
async fn the_participant_is_the_assignee() {
    let only = |did: &str| {
        gate_over(vec![OdrlConstraint::atomic(
            "eunomia:participant",
            "odrl:eq",
            did,
        )])
        .0
    };
    let ours = only("did:c").admit(DataAccessGate::HTTP_PULL, &tp()).await;
    let other = only("did:x").admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert_eq!(ours, Admission::Admitted(None));
    assert!(
        matches!(other, Admission::Denied(Denial::Policy(_))),
        "{other:?}"
    );
}

/// Past the count of one alternative the other still permits, and denied uses are refunded.
#[tokio::test]
async fn a_count_with_an_alternative_is_no_hard_limit() {
    let until = |date: &str| {
        gate_over(vec![OdrlConstraint::Or(vec![
            OdrlConstraint::atomic("odrl:count", "odrl:lteq", 2),
            OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", date),
        ])])
    };
    let (open, store) = until("2999-01-01");
    for _ in 0..4 {
        let admission = open.admit(DataAccessGate::HTTP_PULL, &tp()).await;
        assert!(matches!(admission, Admission::Admitted(Some(_))));
    }
    assert_eq!(current_uses(&store).await, 4);

    let (closed, closed_store) = until("2020-01-01");
    for _ in 0..2 {
        let admission = closed.admit(DataAccessGate::HTTP_PULL, &tp()).await;
        assert!(matches!(admission, Admission::Admitted(Some(_))));
    }
    let third = closed.admit(DataAccessGate::HTTP_PULL, &tp()).await;
    assert!(matches!(third, Admission::Denied(_)), "{third:?}");
    assert_eq!(current_uses(&closed_store).await, 2);
}

/// An agreement that asks for a credential serves only while its assignee holds it.
#[tokio::test]
async fn a_credential_of_the_agreement_is_asked_at_each_access() {
    let asks = || {
        vec![OdrlConstraint::atomic(
            "eunomia:credentialType",
            "odrl:eq",
            "Iso27001",
        )]
    };
    for (held, served) in [
        (
            Some(HeldCredentials::Verified(vec![
                VerifiedCredential::of_type("Iso27001"),
            ])),
            true,
        ),
        (Some(HeldCredentials::Verified(Vec::new())), false),
        (Some(HeldCredentials::Unknown), false),
        (None, false),
    ] {
        let (gate, _) = gate_holding(asks(), held.clone());
        let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp()).await;
        assert_eq!(admission == Admission::Admitted(None), served, "{held:?}");
    }
}

/// Stateless non-credential policies touch neither `reserve_use` nor `PeerCredentialsTrait`.
#[tokio::test]
async fn stateless_policy_makes_zero_state_mutations_and_zero_credential_pip_calls() {
    let ext = frozen();
    let policy = OdrlPolicy::agreement(AGREEMENT_ID, "urn:dataset:1", "did:p", "did:c").permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:lt",
            "2999-01-01",
        )],
    );
    let compiled = Arc::new(ext.compiler.compile(&policy).unwrap());
    let store = InMemoryPolicyGroupStore::new();
    let persisted = store
        .put_group(&NewCompiledPolicyGroup {
            group_id: group_id(),
            family: PolicyFamily::Contract,
            status: PolicyGroupStatus::Active,
            assigner: Some("did:p".into()),
            assignee: Some("did:c".into()),
            signed_at: None,
            valid_from: None,
            valid_until: None,
            runtime_state: serde_json::json!({}),
            policies: vec![CompiledPolicyItem {
                seq: 0,
                source_id: AGREEMENT_ID.into(),
                engine: compiled.engine().to_string(),
                plan: compiled,
            }],
        })
        .await
        .unwrap();

    // Only `resolve_group` once is expected; `reserve_use`, `refund_use`, and `PeerCredentialsTrait`
    // have zero expectations and would panic if invoked.
    let mut port = MockTransferPolicyPortTrait::new();
    port.expect_resolve_group().times(1).returning(move |_| {
        Ok(ResolvedTransferPolicies {
            agreement_id: AGREEMENT_ID.into(),
            group: persisted.clone(),
        })
    });
    let peer_creds = MockPeerCredentialsTrait::new();
    let gate = DataAccessGate::new(
        Arc::new(port),
        ext.pdp.clone(),
        CredentialSource::new(Arc::new(peer_creds)),
    );

    assert_eq!(
        gate.admit(DataAccessGate::HTTP_PULL, &tp()).await,
        Admission::Admitted(None)
    );
    assert_eq!(
        gate.admit(DataAccessGate::HTTP_PULL, &tp()).await,
        Admission::Admitted(None)
    );
}

/// `admit_with_ttl(..., Duration::ZERO)` bypasses both group and credential L1 caches on every hop.
#[tokio::test]
async fn cascading_ttl_zero_bypasses_both_group_and_credential_l1_caches() {
    let ext = frozen().knowing(ContextPart::Credentials);
    let policy = OdrlPolicy::agreement(AGREEMENT_ID, "urn:dataset:1", "did:p", "did:c").permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "eunomia:credentialType",
            "odrl:eq",
            "Iso27001",
        )],
    );
    let compiled = Arc::new(ext.compiler.compile(&policy).unwrap());
    let store = InMemoryPolicyGroupStore::new();
    let persisted = store
        .put_group(&NewCompiledPolicyGroup {
            group_id: group_id(),
            family: PolicyFamily::Contract,
            status: PolicyGroupStatus::Active,
            assigner: Some("did:p".into()),
            assignee: Some("did:c".into()),
            signed_at: None,
            valid_from: None,
            valid_until: None,
            runtime_state: serde_json::json!({}),
            policies: vec![CompiledPolicyItem {
                seq: 0,
                source_id: AGREEMENT_ID.into(),
                engine: compiled.engine().to_string(),
                plan: compiled,
            }],
        })
        .await
        .unwrap();

    // 1 load for two cached (10 s) calls + 2 loads for two zero-TTL calls = 3 total loads & PIP queries.
    let mut port = MockTransferPolicyPortTrait::new();
    port.expect_resolve_group().times(3).returning(move |_| {
        Ok(ResolvedTransferPolicies {
            agreement_id: AGREEMENT_ID.into(),
            group: persisted.clone(),
        })
    });
    let mut peer_creds = MockPeerCredentialsTrait::new();
    peer_creds
        .expect_credentials()
        .times(3)
        .returning(|_| Ok(vec![VerifiedCredential::of_type("Iso27001")]));

    let gate = DataAccessGate::new(
        Arc::new(port),
        ext.pdp.clone(),
        CredentialSource::new(Arc::new(peer_creds)),
    );

    // Cached burst (10s default): 1 group load + 1 credential lookup across 2 requests.
    assert_eq!(
        gate.admit_with_ttl(DataAccessGate::HTTP_PULL, &tp(), Duration::from_secs(10))
            .await,
        Admission::Admitted(None)
    );
    assert_eq!(
        gate.admit_with_ttl(DataAccessGate::HTTP_PULL, &tp(), Duration::from_secs(10))
            .await,
        Admission::Admitted(None)
    );

    // Connector override `policyCacheTtlSecs: 0`: bypasses both L1 caches on each request.
    assert_eq!(
        gate.admit_with_ttl(DataAccessGate::HTTP_PULL, &tp(), Duration::ZERO)
            .await,
        Admission::Admitted(None)
    );
    assert_eq!(
        gate.admit_with_ttl(DataAccessGate::HTTP_PULL, &tp(), Duration::ZERO)
            .await,
        Admission::Admitted(None)
    );
}
