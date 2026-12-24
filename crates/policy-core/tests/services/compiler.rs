//! The compiler: every problem of a policy at once, one `POLICY_*` code each.

use common_validation::ViolationCode;
use policy_core::PolicyCodes;
use policy_spi::odrl::{OdrlConstraint, OdrlPolicy, OdrlRule, OdrlVocab, RightOperand};
use serde_json::json;

use crate::support::pieces::TestPieces;

fn agreement() -> OdrlPolicy {
    OdrlPolicy::agreement("urn:agreement:1", "urn:dataset:1", "did:web:p", "did:web:c")
}

fn codes(policy: &OdrlPolicy) -> Vec<ViolationCode> {
    match TestPieces::compiler().compile(policy) {
        Ok(_) => Vec::new(),
        Err(found) => found.iter().map(|v| v.code).collect(),
    }
}

/// `use` without constraints, as the TCK agrees, compiles.
#[test]
fn bare_use_compiles() {
    assert!(codes(&agreement().permit("odrl:use", vec![])).is_empty());
}

/// A date limit on `use` compiles to its rule.
#[test]
fn date_limit_compiles() {
    let policy = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:lt",
            "2027-01-01",
        )],
    );
    let compiled = TestPieces::compiler().compile(&policy).unwrap();
    assert_eq!(compiled.permissions()[0].action(), "odrl:use");
}

/// Terms outside the subset are POLICY_UNSUPPORTED.
#[test]
fn duty_is_unsupported() {
    let mut policy = agreement().permit("odrl:use", vec![]);
    policy.permissions[0]
        .unsupported
        .push(OdrlVocab::odrl("duty"));
    assert_eq!(codes(&policy), vec![PolicyCodes::POLICY_UNSUPPORTED]);
}

/// An action, operator or left operand with no piece is POLICY_TERM_NOT_COVERED.
#[test]
fn unknown_terms_are_not_covered() {
    let policy = agreement().permit("odrl:print", vec![]).permit(
        "odrl:use",
        vec![
            OdrlConstraint::atomic("odrl:spatial", "odrl:lt", "x"),
            OdrlConstraint::atomic("odrl:dateTime", "odrl:hasPart", "x"),
        ],
    );
    assert_eq!(
        codes(&policy),
        vec![PolicyCodes::POLICY_TERM_NOT_COVERED; 3]
    );
}

/// An operator not meant for the left operand's kind is POLICY_OPERATOR_NOT_FOR_TYPE.
#[test]
fn list_operator_on_instant_is_refused() {
    let policy = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:isAnyOf",
            "2027-01-01",
        )],
    );
    assert_eq!(
        codes(&policy),
        vec![PolicyCodes::POLICY_OPERATOR_NOT_FOR_TYPE]
    );
}

/// A right operand that is not of the left operand's kind is POLICY_BAD_RIGHT_OPERAND.
#[test]
fn bad_date_is_refused() {
    let policy = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:lt",
            "next year",
        )],
    );
    assert_eq!(codes(&policy), vec![PolicyCodes::POLICY_BAD_RIGHT_OPERAND]);
    let mut iri = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "x")],
    );
    if let OdrlConstraint::Atomic { right_operand, .. } = &mut iri.permissions[0].constraints[0] {
        *right_operand = RightOperand::Iri("urn:x".into());
    }
    assert_eq!(codes(&iri), vec![PolicyCodes::POLICY_BAD_RIGHT_OPERAND]);
}

/// A left operand no phase deciding the action knows is POLICY_OPERAND_NOT_PLACEABLE.
#[test]
fn operand_without_phase_is_not_placeable() {
    let mut rule = OdrlRule::new(OdrlVocab::iri(OdrlVocab::READ));
    rule.constraints.push(OdrlConstraint::Atomic {
        left_operand: OdrlVocab::iri("eunomia:offerOnly"),
        operator: OdrlVocab::odrl("isAnyOf"),
        right_operand: RightOperand::Literal {
            value: json!("x"),
            datatype: None,
        },
        unsupported: Vec::new(),
    });
    let mut policy = agreement();
    policy.permissions.push(rule);
    assert_eq!(
        codes(&policy),
        vec![PolicyCodes::POLICY_OPERAND_NOT_PLACEABLE]
    );
}

/// Every problem comes out at once, prohibitions included.
#[test]
fn all_problems_come_out_together() {
    let policy = agreement()
        .permit(
            "odrl:use",
            vec![OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "never")],
        )
        .prohibit("odrl:print", vec![]);
    assert_eq!(
        codes(&policy),
        vec![
            PolicyCodes::POLICY_BAD_RIGHT_OPERAND,
            PolicyCodes::POLICY_TERM_NOT_COVERED
        ]
    );
}

/// Codes have stable names for the API.
#[test]
fn codes_have_names() {
    assert_eq!(
        PolicyCodes::name(PolicyCodes::POLICY_DENIED),
        Some("POLICY_DENIED")
    );
    assert_eq!(PolicyCodes::POLICY_DENIED.0, 2000);
}

/// `count` is 1-based: `count lteq 10` allows 10 uses and `count lt 10` allows 9.
#[test]
fn usage_limit_comes_from_count_bounds() {
    let lteq_ten = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic("odrl:count", "odrl:lteq", 10)],
    );
    assert_eq!(
        TestPieces::compiler()
            .compile(&lteq_ten)
            .unwrap()
            .usage_limit(),
        Some(10)
    );

    let lteq_four = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic("odrl:count", "odrl:lteq", 4)],
    );
    assert_eq!(
        TestPieces::compiler()
            .compile(&lteq_four)
            .unwrap()
            .usage_limit(),
        Some(4)
    );

    let lt_ten = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic("odrl:count", "odrl:lt", 10)],
    );
    assert_eq!(
        TestPieces::compiler()
            .compile(&lt_ten)
            .unwrap()
            .usage_limit(),
        Some(9)
    );

    let lt_one = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic("odrl:count", "odrl:lt", 1)],
    );
    assert_eq!(
        TestPieces::compiler()
            .compile(&lt_one)
            .unwrap()
            .usage_limit(),
        Some(0)
    );

    let bare = TestPieces::compiler()
        .compile(&agreement().permit("odrl:use", vec![]))
        .unwrap();
    assert_eq!(bare.usage_limit(), None);
}

/// An alternative without a count leaves the uses unbounded, but they are still counted.
#[test]
fn usage_limit_is_none_when_an_alternative_does_not_count() {
    let count = |n: u64| OdrlConstraint::atomic("odrl:count", "odrl:lteq", n);
    let date = || OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2030-01-01");
    let compiled = |policy| TestPieces::compiler().compile(&policy).unwrap();

    let open =
        compiled(agreement().permit("odrl:use", vec![OdrlConstraint::Or(vec![count(2), date()])]));
    assert_eq!(open.usage_limit(), None);
    assert!(open.counts_uses());

    let widest = compiled(agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::Or(vec![count(2), count(5)])],
    ));
    assert_eq!(widest.usage_limit(), Some(5));

    let two_permissions = compiled(
        agreement()
            .permit("odrl:use", vec![count(2)])
            .permit("odrl:use", vec![date()]),
    );
    assert_eq!(two_permissions.usage_limit(), None);
    assert!(two_permissions.counts_uses());
}

/// The window ends at the first time bound: a date or a duration since signing.
#[test]
fn valid_until_takes_the_first_time_bound() {
    let signed = chrono::DateTime::parse_from_rfc3339("2026-12-14T10:00:00Z")
        .unwrap()
        .to_utc();
    let policy = agreement().permit(
        "odrl:use",
        vec![
            OdrlConstraint::atomic("eunomia:sinceAgreement", "odrl:lt", "P90D"),
            OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2027-12-31T23:59:59Z"),
        ],
    );
    let compiled = TestPieces::compiler().compile(&policy).unwrap();
    assert_eq!(
        compiled.valid_until(signed).map(|t| t.to_rfc3339()),
        Some("2027-03-14T10:00:00+00:00".into())
    );
}

/// A permission with no time bound leaves the window open.
#[test]
fn valid_until_is_open_without_time_bounds() {
    let signed = chrono::Utc::now();
    let policy = agreement()
        .permit(
            "odrl:use",
            vec![OdrlConstraint::atomic(
                "odrl:dateTime",
                "odrl:lt",
                "2027-01-01",
            )],
        )
        .permit("odrl:use", vec![]);
    let compiled = TestPieces::compiler().compile(&policy).unwrap();
    assert_eq!(compiled.valid_until(signed), None);
}

/// Bounds on one operand that leave no value are POLICY_CONTRADICTION.
#[test]
fn disjoint_bounds_contradict() {
    let policy = agreement().permit(
        "odrl:use",
        vec![
            OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2027-01-01"),
            OdrlConstraint::atomic("odrl:dateTime", "odrl:gt", "2027-06-01"),
        ],
    );
    assert_eq!(codes(&policy), vec![PolicyCodes::POLICY_CONTRADICTION]);
}

/// Bounds that leave a window are coherent.
#[test]
fn overlapping_bounds_compile() {
    let policy = agreement().permit(
        "odrl:use",
        vec![
            OdrlConstraint::atomic("odrl:dateTime", "odrl:gt", "2027-01-01"),
            OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2027-06-01"),
        ],
    );
    assert!(codes(&policy).is_empty());
}

/// An offer whose permissions end at different times is POLICY_MULTIPLE_VALIDITY.
#[test]
fn an_offer_opens_one_window() {
    let mut policy = agreement()
        .permit(
            "odrl:use",
            vec![OdrlConstraint::atomic(
                "eunomia:sinceAgreement",
                "odrl:lt",
                "P90D",
            )],
        )
        .permit(
            "odrl:use",
            vec![OdrlConstraint::atomic(
                "eunomia:sinceAgreement",
                "odrl:lt",
                "P180D",
            )],
        );
    policy.kind = policy_spi::odrl::PolicyKind::Offer;
    assert_eq!(codes(&policy), vec![PolicyCodes::POLICY_MULTIPLE_VALIDITY]);
}

/// Too many constraints is POLICY_TOO_LARGE, before anything else is read.
#[test]
fn an_oversized_policy_is_refused() {
    let many = (0..300)
        .map(|_| OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2027-01-01"))
        .collect();
    let policy = agreement().permit("odrl:use", many);
    assert_eq!(codes(&policy), vec![PolicyCodes::POLICY_TOO_LARGE]);
}

/// An offer asking for more than the connector maximum is POLICY_EXCEEDS_CONNECTOR_LIMIT; an
/// agreement already signed still compiles.
#[test]
fn a_duration_past_the_maximum_is_refused() {
    let mut policy = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "eunomia:sinceAgreement",
            "odrl:lt",
            "P2Y",
        )],
    );
    let compiler = TestPieces::compiler().with_max_duration(chrono::TimeDelta::days(365));
    assert!(compiler.compile(&policy).is_ok());
    policy.kind = policy_spi::odrl::PolicyKind::Offer;
    let found = compiler.compile(&policy).unwrap_err();
    assert_eq!(
        found.iter().map(|v| v.code).collect::<Vec<_>>(),
        vec![PolicyCodes::POLICY_EXCEEDS_CONNECTOR_LIMIT]
    );
}

/// Every code is published in the OpenAPI enum the GUI explains (A15).
#[test]
fn every_code_is_in_the_openapi() {
    let spec = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../static/specs/openapi/extensions/extensions.yaml"
    ))
    .expect("the extensions spec");
    for (_, name) in PolicyCodes::NAMES {
        assert!(
            spec.contains(&format!("      - {name}\n")),
            "{name} is not in the OpenAPI"
        );
    }
}

/// Only what the data request knows, or a ban on reading, needs a decision at each access.
#[test]
fn per_access_is_what_transfer_start_cannot_decide() {
    let compiled = |policy| {
        TestPieces::compiler()
            .compile(&policy)
            .unwrap()
            .per_access()
    };
    let count = OdrlConstraint::atomic("odrl:count", "odrl:lt", 10);
    let until = OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2027-01-01");
    assert!(compiled(agreement().permit("odrl:use", vec![count])));
    assert!(!compiled(agreement().permit("odrl:use", vec![until])));
    assert!(compiled(
        agreement()
            .permit("odrl:use", vec![])
            .prohibit("odrl:read", vec![])
    ));
}
