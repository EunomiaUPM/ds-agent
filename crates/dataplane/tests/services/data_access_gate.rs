//! `DataAccessGate`: data requests decided at `DataAccess` with the real engine, the agreement
//! from a mocked control plane and the in-memory usage counter.

use std::str::FromStr;
use std::sync::Arc;

use common::extensions::{ExtensionContext, ExtensionsConfig};
use dataplane::proxy::{
    Admission, DataAccessGate, GatedAgreement, MockTransferAgreementsTrait, UsageCounter,
};
use policy_api::entities::{AgreementContext, RequestContext};
use policy_api::odrl::{OdrlConstraint, OdrlPolicy};
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use urn::Urn;
use ymir_core::errors::Errors;

fn frozen() -> FrozenExtensions {
    FrozenExtensions::freeze(
        ExtensionContext::bare(),
        ExtensionsConfig::default(),
        |tables| Arc::new(PolicyEngine::new(tables)),
    )
    .expect("the linked pieces freeze")
}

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
    let mut agreements = MockTransferAgreementsTrait::new();
    agreements.expect_agreement_of().returning(move |_| {
        Ok(GatedAgreement {
            agreement: AgreementContext {
                id: "urn:agreement:gold".into(),
                assigner: "p".into(),
                assignee: "c".into(),
                signed_at: None,
                active: true,
            },
            policies: vec![compiled.clone()],
        })
    });
    let usage = Arc::new(UsageCounter::in_memory());
    let gate = DataAccessGate::new(Arc::new(agreements), ext.pdp.clone(), usage.clone());
    (gate, usage)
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
