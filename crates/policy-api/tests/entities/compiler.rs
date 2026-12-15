//! The compiler: every problem of a policy at once, one `POLICY_*` code each.

use common::validation::ViolationCode;
use policy_api::entities::codes::PolicyCodes;
use policy_api::odrl::{OdrlConstraint, OdrlPolicy, OdrlRule, RightOperand, Vocab};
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
    policy.permissions[0].unsupported.push(Vocab::odrl("duty"));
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
    let mut rule = OdrlRule::new(Vocab::iri(Vocab::READ));
    rule.constraints.push(OdrlConstraint::Atomic {
        left_operand: Vocab::iri("eunomia:offerOnly"),
        operator: Vocab::odrl("isAnyOf"),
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

/// A `count lt 10` permission is reserved against 10; without one nothing is counted.
#[test]
fn usage_limit_comes_from_count_bounds() {
    let counted = agreement().permit(
        "odrl:use",
        vec![OdrlConstraint::atomic("odrl:count", "odrl:lt", 10)],
    );
    let compiled = TestPieces::compiler().compile(&counted).unwrap();
    assert_eq!(compiled.usage_limit(), Some(10));
    let bare = TestPieces::compiler()
        .compile(&agreement().permit("odrl:use", vec![]))
        .unwrap();
    assert_eq!(bare.usage_limit(), None);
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
            vec![OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2027-01-01")],
        )
        .permit("odrl:use", vec![]);
    let compiled = TestPieces::compiler().compile(&policy).unwrap();
    assert_eq!(compiled.valid_until(signed), None);
}
