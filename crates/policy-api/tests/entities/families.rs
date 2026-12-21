//! The two families: governance compiles apart from contracts, and neither takes the other's
//! rules; a governance denial tells a peer only what it may know.

use common::validation::{Violation, ViolationCode, Violations};
use policy_api::entities::codes::PolicyCodes;
use policy_api::odrl::{OdrlConstraint, OdrlPolicy, PolicyKind};

use crate::support::pieces::TestPieces;

const DATASET: &str = "urn:dataset:1";

fn governance() -> OdrlPolicy {
    OdrlPolicy::new(PolicyKind::Set)
}

fn agreement() -> OdrlPolicy {
    OdrlPolicy::agreement("urn:agreement:1", DATASET, "did:web:p", "did:web:c")
}

fn governance_codes(policy: &OdrlPolicy) -> Vec<ViolationCode> {
    match TestPieces::compiler().governance(DATASET, policy) {
        Ok(_) => Vec::new(),
        Err(found) => found.iter().map(|v| v.code).collect(),
    }
}

fn contract_codes(policy: &OdrlPolicy) -> Vec<ViolationCode> {
    match TestPieces::compiler().compile(policy) {
        Ok(_) => Vec::new(),
        Err(found) => found.iter().map(|v| v.code).collect(),
    }
}

/// Granting a capability, with a constraint governance can read, compiles.
#[test]
fn a_governance_grant_compiles() {
    let policy = governance().permit(
        "eunomia:negotiate",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:lt",
            "2027-01-01",
        )],
    );
    let compiled = TestPieces::compiler().governance(DATASET, &policy).unwrap();
    assert_eq!(compiled.resource(), DATASET);
}

/// Governance only grants: a prohibition is POLICY_UNSUPPORTED.
#[test]
fn governance_refuses_prohibitions() {
    let policy = governance().prohibit("eunomia:discover", vec![]);
    assert_eq!(
        governance_codes(&policy),
        vec![PolicyCodes::POLICY_UNSUPPORTED]
    );
}

/// A contract action in governance is POLICY_WRONG_FAMILY.
#[test]
fn governance_refuses_contract_actions() {
    let policy = governance().permit("odrl:use", vec![]);
    assert_eq!(
        governance_codes(&policy),
        vec![PolicyCodes::POLICY_WRONG_FAMILY]
    );
}

/// A capability in a contract is POLICY_WRONG_FAMILY.
#[test]
fn contracts_refuse_capabilities() {
    let policy = agreement().permit("eunomia:discover", vec![]);
    assert_eq!(
        contract_codes(&policy),
        vec![PolicyCodes::POLICY_WRONG_FAMILY]
    );
}

/// A `Set` is governance: compiling it as a contract is POLICY_WRONG_FAMILY.
#[test]
fn a_set_is_not_a_contract() {
    let policy = governance().permit("odrl:use", vec![]);
    assert_eq!(
        contract_codes(&policy),
        vec![PolicyCodes::POLICY_WRONG_FAMILY]
    );
}

/// Governance never reads the offer, so an operand that needs it cannot be placed.
#[test]
fn governance_cannot_read_the_offer() {
    let policy = governance().permit(
        "eunomia:negotiate",
        vec![OdrlConstraint::atomic(
            "eunomia:offerOnly",
            "odrl:isAnyOf",
            "x",
        )],
    );
    let codes = governance_codes(&policy);
    assert!(
        codes.contains(&PolicyCodes::POLICY_OPERAND_NOT_PLACEABLE),
        "{codes:?}"
    );
}

/// A peer that may not discover sees a 404, one that may a 403, and other denials stay.
#[test]
fn a_peer_learns_only_what_governance_lets_it() {
    let one = |code| Violations::one(Violation::new("policy", code, "the policy, in full"));
    assert_eq!(
        PolicyCodes::peer_view(&one(PolicyCodes::POLICY_HIDDEN)).map(|v| v.0),
        Some(404)
    );
    let (status, message) = PolicyCodes::peer_view(&one(PolicyCodes::POLICY_NOT_GRANTED)).unwrap();
    assert_eq!(status, 403);
    assert!(!message.contains("in full"));
    assert_eq!(
        PolicyCodes::peer_view(&one(PolicyCodes::POLICY_DENIED)),
        None
    );
}
