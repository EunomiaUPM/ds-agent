//! `PolicyEngine::decide` over compiled policies: permits, prohibitions, pending and unknown.

use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use common::extensions::{ExtensionContext, ExtensionsConfig, Freezer};
use policy_api::compiled::{CompiledPolicy, PolicyCompiler};
use policy_api::entities::Vocabulary;
use policy_api::entities::{AgreementContext, EvalContextBuilder, PolicyFamily, PolicyPhase};
use policy_api::extensions::PolicyExtensions;
use policy_api::odrl::{ConflictStrategy, OdrlConstraint, OdrlPolicy, Vocab};
use policy_api::services::decision::{DecisionRequest, PolicyDecisionPointTrait};
use policy_api::services::vocabulary::service::CoreVocabulary;
use policy_engine::PolicyEngine;

struct Fixture {
    extensions: Arc<PolicyExtensions>,
}

impl Fixture {
    fn new() -> Self {
        let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
        let extensions = Arc::new(PolicyExtensions::freeze(&mut freezer));
        freezer.finish().expect("core pieces freeze");
        Self { extensions }
    }

    fn compile(&self, policy: OdrlPolicy) -> Arc<CompiledPolicy> {
        Arc::new(
            PolicyCompiler::new(
                self.extensions.clone(),
                Arc::new(CoreVocabulary::new(Vocabulary::core())),
            )
            .compile(&policy)
            .expect("compiles"),
        )
    }

    async fn decide(
        &self,
        phase: PolicyPhase,
        policies: Vec<Arc<CompiledPolicy>>,
        now: &str,
        signed: Option<&str>,
    ) -> policy_api::entities::Decision {
        let mut cx = EvalContextBuilder::new(Self::at(now));
        if let Some(signed) = signed {
            cx.agreement(AgreementContext {
                id: "urn:agreement:1".into(),
                assigner: "did:web:p".into(),
                assignee: "did:web:c".into(),
                signed_at: Some(Self::at(signed)),
                active: true,
                valid_until: None,
            });
        }
        let request = DecisionRequest {
            phase,
            family: PolicyFamily::Contract,
            action: phase.action().to_string(),
            policies,
            context: cx.build(),
        };
        PolicyEngine::new(self.extensions.clone())
            .decide(&request)
            .await
    }

    /// A negotiation decision judged from `now` to `until`.
    async fn decide_over(
        &self,
        policies: Vec<Arc<CompiledPolicy>>,
        now: &str,
        until: &str,
    ) -> policy_api::entities::Decision {
        let mut cx = EvalContextBuilder::new(Self::at(now));
        cx.until(Self::at(until));
        let request = DecisionRequest {
            phase: PolicyPhase::ContractNegotiation,
            family: PolicyFamily::Contract,
            action: PolicyPhase::ContractNegotiation.action().to_string(),
            policies,
            context: cx.build(),
        };
        PolicyEngine::new(self.extensions.clone())
            .decide(&request)
            .await
    }

    fn at(raw: &str) -> DateTime<Utc> {
        raw.parse().expect("an RFC 3339 instant")
    }
}

fn agreement() -> OdrlPolicy {
    OdrlPolicy::agreement("urn:agreement:1", "urn:dataset:1", "did:web:p", "did:web:c")
}

fn until_2027() -> OdrlPolicy {
    agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:lt",
            "2027-01-01",
        )],
    )
}

/// The core freezes `use`, `read`, four left operands and ten operators.
#[test]
fn core_pieces_are_linked() {
    let fx = Fixture::new();
    assert_eq!(fx.extensions.operators.len(), 10);
    assert_eq!(fx.extensions.left_operands.len(), 5);
    assert!(fx.extensions.includes("odrl:use", "odrl:read"));
    assert!(!fx.extensions.includes("odrl:read", "odrl:use"));
}

/// `use` without constraints, as in the TCK, permits a transfer.
#[tokio::test]
async fn bare_use_permits() {
    let fx = Fixture::new();
    let policy = fx.compile(agreement().permit("odrl:use", vec![]));
    let d = fx
        .decide(
            PolicyPhase::TransferStart,
            vec![policy],
            "2026-12-14T00:00:00Z",
            None,
        )
        .await;
    assert!(d.is_permit());
}

/// A date limit permits before the date and denies after it, saying why.
#[tokio::test]
async fn date_limit_permits_before_and_denies_after() {
    let fx = Fixture::new();
    let policy = fx.compile(until_2027());
    let before = fx
        .decide(
            PolicyPhase::TransferStart,
            vec![policy.clone()],
            "2026-12-31T23:59:59Z",
            None,
        )
        .await;
    assert!(before.is_permit());
    assert!(before.values.contains_key("odrl:dateTime"));
    let after = fx
        .decide(
            PolicyPhase::TransferStart,
            vec![policy],
            "2027-01-01T00:00:00Z",
            None,
        )
        .await;
    assert!(!after.is_permit());
    assert!(after.reasons[0].message.contains("odrl:dateTime odrl:lt"));
}

/// A permission of `use` covers `read`; one of `read` does not cover `use`.
#[tokio::test]
async fn read_is_included_in_use() {
    let fx = Fixture::new();
    let read_only = fx.compile(agreement().permit("odrl:read", vec![]));
    let transfer = fx
        .decide(
            PolicyPhase::TransferStart,
            vec![read_only.clone()],
            "2026-12-14T00:00:00Z",
            None,
        )
        .await;
    assert!(!transfer.is_permit());
    let access = fx
        .decide(
            PolicyPhase::DataAccess,
            vec![fx.compile(agreement().permit("odrl:use", vec![]))],
            "2026-12-14T00:00:00Z",
            None,
        )
        .await;
    assert!(access.is_permit());
}

/// Without a signing instant in the context, `sinceAgreement` is pending, which passes here.
#[tokio::test]
async fn missing_agreement_is_pending_where_allowed() {
    let fx = Fixture::new();
    let policy = fx.compile(agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            Vocab::SINCE_AGREEMENT,
            "odrl:lt",
            "P90D",
        )],
    ));
    let d = fx
        .decide(
            PolicyPhase::TransferStart,
            vec![policy],
            "2026-12-14T00:00:00Z",
            None,
        )
        .await;
    assert!(d.is_permit());
    assert_eq!(d.pending, vec![Vocab::SINCE_AGREEMENT.to_string()]);
}

/// `sinceAgreement` measures from the signature.
#[tokio::test]
async fn since_agreement_measures_from_signature() {
    let fx = Fixture::new();
    let policy = fx.compile(agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            Vocab::SINCE_AGREEMENT,
            "odrl:lt",
            "P90D",
        )],
    ));
    let inside = fx
        .decide(
            PolicyPhase::TransferStart,
            vec![policy.clone()],
            "2027-01-30T00:00:00Z",
            Some("2026-12-01T00:00:00Z"),
        )
        .await;
    assert!(inside.is_permit());
    let outside = fx
        .decide(
            PolicyPhase::TransferStart,
            vec![policy],
            "2027-03-15T00:00:00Z",
            Some("2026-12-01T00:00:00Z"),
        )
        .await;
    assert!(!outside.is_permit());
    assert_eq!(
        outside.values["eunomia:sinceAgreement"],
        TimeDelta::days(104).into()
    );
}

/// A prohibition that holds denies, unless the policy says permissions win.
#[tokio::test]
async fn prohibition_denies_unless_conflict_is_perm() {
    let fx = Fixture::new();
    let clash = agreement().permit("odrl:use", vec![]).prohibit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:gt",
            "2026-01-01",
        )],
    );
    let mut perm = clash.clone();
    perm.conflict = Some(ConflictStrategy::Perm);
    let now = "2026-12-14T00:00:00Z";
    assert!(!fx
        .decide(
            PolicyPhase::TransferStart,
            vec![fx.compile(clash)],
            now,
            None
        )
        .await
        .is_permit());
    assert!(fx
        .decide(
            PolicyPhase::TransferStart,
            vec![fx.compile(perm)],
            now,
            None
        )
        .await
        .is_permit());
}

/// Every policy must permit, and no policy at all denies.
#[tokio::test]
async fn policies_combine_with_and() {
    let fx = Fixture::new();
    let open = fx.compile(agreement().permit("odrl:use", vec![]));
    let closed = fx.compile(until_2027());
    let now = "2027-06-01T00:00:00Z";
    assert!(!fx
        .decide(PolicyPhase::TransferStart, vec![open, closed], now, None)
        .await
        .is_permit());
    assert!(!fx
        .decide(PolicyPhase::TransferStart, vec![], now, None)
        .await
        .is_permit());
}

/// An `or` holds when one branch does.
#[tokio::test]
async fn or_holds_with_one_branch() {
    let fx = Fixture::new();
    let policy = fx.compile(agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::Or(vec![
            OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2026-01-01"),
            OdrlConstraint::atomic("odrl:dateTime", "odrl:gteq", "2026-06-01"),
        ])],
    ));
    assert!(fx
        .decide(
            PolicyPhase::TransferStart,
            vec![policy],
            "2026-12-14T00:00:00Z",
            None
        )
        .await
        .is_permit());
}

/// Negotiating, a window that opens later is pending, not denied.
#[tokio::test]
async fn a_later_window_is_pending_while_negotiating() {
    let fx = Fixture::new();
    let from_june = fx.compile(agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:gt",
            "2027-06-01",
        )],
    ));
    let d = fx
        .decide_over(
            vec![from_june],
            "2026-12-14T00:00:00Z",
            "2027-12-14T00:00:00Z",
        )
        .await;
    assert!(d.is_permit());
}

/// Negotiating, a window already closed denies.
#[tokio::test]
async fn a_closed_window_denies_while_negotiating() {
    let fx = Fixture::new();
    let d = fx
        .decide_over(
            vec![fx.compile(until_2027())],
            "2027-02-01T00:00:00Z",
            "2028-02-01T00:00:00Z",
        )
        .await;
    assert!(!d.is_permit());
}

/// Negotiating, a window that closes after the whole span holds.
#[tokio::test]
async fn a_window_covering_the_span_holds() {
    let fx = Fixture::new();
    let d = fx
        .decide_over(
            vec![fx.compile(until_2027())],
            "2026-01-01T00:00:00Z",
            "2026-06-01T00:00:00Z",
        )
        .await;
    assert!(d.is_permit());
    assert!(d.pending.is_empty());
}

/// Terms the core vocabulary admits and no linked piece evaluates are boot notices.
#[test]
fn uncovered_terms_are_reported_at_boot() {
    let frozen = policy_api::setup::FrozenExtensions::freeze(
        ExtensionContext::bare(),
        ExtensionsConfig::default(),
        |tables| Arc::new(policy_engine::PolicyEngine::new(tables)),
    )
    .unwrap();
    let uncovered: Vec<&str> = frozen
        .catalogue
        .findings
        .iter()
        .filter(|f| f.code == common::extensions::FindingCode::TermNotCovered)
        .map(|f| f.entry.as_str())
        .collect();
    assert!(
        uncovered.iter().any(|e| e.contains("eunomia:pathPattern")),
        "{uncovered:?}"
    );
    assert!(
        !uncovered.iter().any(|e| e.contains("odrl:dateTime")),
        "{uncovered:?}"
    );
}

/// `xone` holds with exactly one branch true and fails when two are.
#[tokio::test]
async fn xone_holds_with_exactly_one_branch() {
    let fx = Fixture::new();
    let either = |second: &str| {
        agreement().permit(
            "odrl:use",
            vec![OdrlConstraint::Xone(vec![
                OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2027-01-01"),
                OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", second),
            ])],
        )
    };
    let one = fx.compile(either("2026-01-01"));
    let both = fx.compile(either("2028-01-01"));
    let now = "2026-06-01T00:00:00Z";
    let signed = Some("2026-05-01T00:00:00Z");

    assert!(fx
        .decide(PolicyPhase::TransferStart, vec![one], now, signed)
        .await
        .is_permit());
    assert!(!fx
        .decide(PolicyPhase::TransferStart, vec![both], now, signed)
        .await
        .is_permit());
}

/// A refinement narrows its action: the rule permits only while it holds too.
#[tokio::test]
async fn a_refinement_must_hold_with_the_rule() {
    let fx = Fixture::new();
    let mut refined = until_2027();
    refined.permissions[0].refinements = vec![OdrlConstraint::atomic(
        "odrl:dateTime",
        "odrl:lt",
        "2026-03-01",
    )];
    let refined = fx.compile(refined);
    let signed = Some("2026-01-01T00:00:00Z");

    assert!(fx
        .decide(
            PolicyPhase::TransferStart,
            vec![refined.clone()],
            "2026-02-01T00:00:00Z",
            signed
        )
        .await
        .is_permit());
    assert!(!fx
        .decide(
            PolicyPhase::TransferStart,
            vec![refined],
            "2026-06-01T00:00:00Z",
            signed
        )
        .await
        .is_permit());
}
