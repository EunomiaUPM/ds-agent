//! `DataAccessGate`: data requests decided at `DataAccess` with the real engine, the agreement
//! from a mocked control plane and the in-memory usage counter.

use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};

use dataplane::proxy::{
    Admission, DataAccessGate, GatedAgreement, MockTransferAgreementsTrait, UsageCounter,
};
use policy_api::entities::{AgreementContext, HeldCredentials, RequestContext, VerifiedCredential};
use policy_api::odrl::{OdrlConstraint, OdrlPolicy};
use urn::Urn;
use ymir_core::errors::Errors;

use crate::support::gates::{frozen, gate_holding, gate_over};

fn tp() -> Urn {
    Urn::from_str("urn:transfer-process:gate-1").unwrap()
}

fn get() -> Option<RequestContext> {
    Some(RequestContext {
        method: "GET".into(),
    })
}

/// A gate over an agreement allowing `GET` up to `limit` uses.
fn gate(limit: u64) -> (DataAccessGate, Arc<UsageCounter>) {
    let (gate, usage, _) = gate_until(limit, None);
    (gate, usage)
}

/// The same gate over an agreement held until `valid_until`, counting its loads.
fn gate_until(
    limit: u64,
    valid_until: Option<DateTime<Utc>>,
) -> (DataAccessGate, Arc<UsageCounter>, Arc<AtomicUsize>) {
    let ext = frozen();
    let policy = OdrlPolicy::agreement("urn:agreement:gold", "urn:dataset:1", "p", "c").permit(
        "odrl:use",
        vec![
            OdrlConstraint::atomic("odrl:count", "odrl:lt", limit),
            OdrlConstraint::atomic("eunomia:httpMethod", "odrl:eq", "GET"),
            OdrlConstraint::atomic("eunomia:agreementActive", "odrl:eq", true),
        ],
    );
    let compiled = Arc::new(ext.compiler.compile(&policy).expect("compiles"));
    let loads = Arc::new(AtomicUsize::new(0));
    let counted = loads.clone();
    let mut agreements = MockTransferAgreementsTrait::new();
    agreements.expect_agreement_of().returning(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        Ok(GatedAgreement {
            agreement: AgreementContext {
                id: "urn:agreement:gold".into(),
                assigner: "p".into(),
                assignee: "c".into(),
                signed_at: None,
                active: true,
                valid_until,
            },
            policies: vec![compiled.clone()],
            credentials: None,
        })
    });
    let usage = Arc::new(UsageCounter::in_memory());
    let gate = DataAccessGate::new(Arc::new(agreements), ext.pdp.clone(), usage.clone());
    (gate, usage, loads)
}

/// A `GET` within the uses is admitted and takes one.
#[tokio::test]
async fn get_within_the_uses_reserves_one() {
    let (gate, usage) = gate(10);
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
    assert!(matches!(admission, Admission::Admitted(Some(_))));
    assert_eq!(usage.current("urn:agreement:gold").await.unwrap(), 1);
}

/// A `POST` is denied and takes no use.
#[tokio::test]
async fn post_is_denied_without_reserving() {
    let (gate, usage) = gate(10);
    let post = Some(RequestContext {
        method: "POST".into(),
    });
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp(), post).await;
    assert!(matches!(admission, Admission::Denied(_)));
    assert_eq!(usage.current("urn:agreement:gold").await.unwrap(), 0);
}

/// Once the uses run out the agreement is exhausted, not merely denied.
#[tokio::test]
async fn the_use_past_the_limit_is_exhausted() {
    let (gate, _) = gate(2);
    for _ in 0..2 {
        let admitted = gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
        assert!(matches!(admitted, Admission::Admitted(Some(_))));
    }
    let third = gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
    assert_eq!(
        third,
        Admission::Exhausted {
            agreement_id: "urn:agreement:gold".into()
        }
    );
}

/// A use that was not served goes back to the agreement.
#[tokio::test]
async fn a_refund_gives_the_use_back() {
    let (gate, usage) = gate(10);
    let Admission::Admitted(Some(reservation)) =
        gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await
    else {
        panic!("admitted");
    };
    gate.refund(reservation).await;
    assert_eq!(usage.current("urn:agreement:gold").await.unwrap(), 0);
}

/// Without a request the method is pending, and `DataAccess` admits no pending.
#[tokio::test]
async fn a_pending_method_denies() {
    let (gate, _) = gate(10);
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp(), None).await;
    assert!(matches!(admission, Admission::Denied(_)));
}

/// An agreement the control plane cannot hand over denies.
#[tokio::test]
async fn an_unloadable_agreement_denies() {
    let mut agreements = MockTransferAgreementsTrait::new();
    agreements
        .expect_agreement_of()
        .returning(|_| Err(Errors::crazy("agreement is not finalized")));
    let gate = DataAccessGate::new(
        Arc::new(agreements),
        frozen().pdp.clone(),
        Arc::new(UsageCounter::in_memory()),
    );
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
    assert!(matches!(admission, Admission::Denied(_)));
}

/// An agreement past its `valid_until` denies, even before the expiry monitor ends it.
#[tokio::test]
async fn an_agreement_past_its_window_denies() {
    let (gate, usage, _) = gate_until(10, Some(Utc::now() - TimeDelta::minutes(1)));
    let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
    assert!(matches!(admission, Admission::Denied(_)));
    assert_eq!(usage.current("urn:agreement:gold").await.unwrap(), 0);
}

/// Forgetting an agreement makes the next request load it again.
#[tokio::test]
async fn forgetting_an_agreement_reloads_it() {
    let (gate, _, loads) = gate_until(10, None);
    gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
    gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
    assert_eq!(loads.load(Ordering::SeqCst), 1);
    gate.forget_agreement("urn:agreement:gold");
    gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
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
    let ours = only("did:c")
        .admit(DataAccessGate::HTTP_PULL, &tp(), get())
        .await;
    let other = only("did:x")
        .admit(DataAccessGate::HTTP_PULL, &tp(), get())
        .await;
    assert_eq!(ours, Admission::Admitted(None));
    assert!(matches!(other, Admission::Denied(_)), "{other:?}");
}

/// Past the count of one alternative the other still permits, and every use is counted.
#[tokio::test]
async fn a_count_with_an_alternative_is_no_hard_limit() {
    let until = |date: &str| {
        gate_over(vec![OdrlConstraint::Or(vec![
            OdrlConstraint::atomic("odrl:count", "odrl:lt", 2),
            OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", date),
        ])])
    };
    let (open, usage) = until("2999-01-01");
    for _ in 0..4 {
        let admission = open.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
        assert!(matches!(admission, Admission::Admitted(Some(_))));
    }
    assert_eq!(usage.current("urn:agreement:gold").await.unwrap(), 4);

    let (closed, _) = until("2020-01-01");
    for _ in 0..2 {
        let admission = closed.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
        assert!(matches!(admission, Admission::Admitted(Some(_))));
    }
    let third = closed.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
    assert!(matches!(third, Admission::Denied(_)), "{third:?}");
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
        let admission = gate.admit(DataAccessGate::HTTP_PULL, &tp(), get()).await;
        assert_eq!(admission == Admission::Admitted(None), served, "{held:?}");
    }
}
