//! Terms the connector cannot know yet are refused when saved (R7), and accepted once it fills
//! them; with the test pieces and the test compiler.

use common::validation::ViolationCode;
use policy_api::entities::codes::PolicyCodes;
use policy_api::entities::ContextPart;
use policy_api::odrl::{OdrlConstraint, OdrlPolicy, PolicyKind};

use crate::support::pieces::TestPieces;

const DATASET: &str = "urn:dataset:1";

fn negotiate_if(constraints: Vec<OdrlConstraint>) -> OdrlPolicy {
    OdrlPolicy::new(PolicyKind::Set).permit("eunomia:negotiate", constraints)
}

fn holds(credential: &str) -> OdrlConstraint {
    OdrlConstraint::atomic("eunomia:credentialType", "odrl:eq", credential)
}

fn codes(result: Result<(), common::validation::Violations>) -> Vec<ViolationCode> {
    match result {
        Ok(()) => Vec::new(),
        Err(found) => found.iter().map(|v| v.code).collect(),
    }
}

/// Without a source of credentials, a policy reading them is POLICY_OPERAND_UNAVAILABLE.
#[test]
fn credentials_are_refused_until_the_connector_knows_them() {
    let policy = negotiate_if(vec![holds("gx:Member")]);
    let result = TestPieces::compiler()
        .governance(DATASET, &policy)
        .map(|_| ());
    assert_eq!(codes(result), vec![PolicyCodes::POLICY_OPERAND_UNAVAILABLE]);
}

/// The refusal leads with the code's name and says what the term waits on.
#[test]
fn the_refusal_says_why() {
    let policy = negotiate_if(vec![holds("gx:Member")]);
    let found = TestPieces::compiler()
        .governance(DATASET, &policy)
        .unwrap_err();
    let message = &found.iter().next().unwrap().message;
    assert!(
        message.starts_with("POLICY_OPERAND_UNAVAILABLE: eunomia:credentialType"),
        "{message}"
    );
    assert!(message.contains("verified credentials"), "{message}");
}

/// A connector that fills the credentials compiles the same policy.
#[test]
fn a_connector_with_credentials_compiles_them() {
    let policy = negotiate_if(vec![holds("gx:Member")]);
    let compiler = TestPieces::compiler().knowing(ContextPart::Credentials);
    assert!(compiler.governance(DATASET, &policy).is_ok());
}

/// Two credentials asked in one rule are no contradiction: a peer holds several.
#[test]
fn two_credentials_in_a_rule_are_no_contradiction() {
    let policy = negotiate_if(vec![holds("gx:Member"), holds("eunomia:Iso27001")]);
    let compiler = TestPieces::compiler().knowing(ContextPart::Credentials);
    assert!(compiler.governance(DATASET, &policy).is_ok());
}

/// Knowing the credentials says nothing of the data space, which stays refused.
#[test]
fn the_data_space_stays_refused() {
    let policy = negotiate_if(vec![OdrlConstraint::atomic(
        "eunomia:dataspace",
        "odrl:eq",
        "urn:dataspace:1",
    )]);
    let compiler = TestPieces::compiler().knowing(ContextPart::Credentials);
    let result = compiler.governance(DATASET, &policy).map(|_| ());
    assert_eq!(codes(result), vec![PolicyCodes::POLICY_OPERAND_UNAVAILABLE]);
}

/// Offers are held to the same rule: a credential asked in a contract is refused too.
#[test]
fn offers_asking_for_credentials_are_refused_too() {
    let offer = OdrlPolicy::agreement("urn:agreement:1", DATASET, "did:web:p", "did:web:c")
        .permit("odrl:use", vec![holds("gx:Member")]);
    let result = TestPieces::compiler().compile(&offer).map(|_| ());
    assert_eq!(codes(result), vec![PolicyCodes::POLICY_OPERAND_UNAVAILABLE]);
}
