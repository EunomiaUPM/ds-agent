//! Commitments: terms a profile says nothing checks, where a policy may write them and what
//! becomes of what the compiler does not understand.

use std::sync::Arc;

use common::validation::ViolationCode;
use policy_api::compiled::{CommitmentKind, PolicyCompiler};
use policy_api::entities::codes::PolicyCodes;
use policy_api::entities::Vocabulary;
use policy_api::odrl::{OdrlConstraint, OdrlPolicy, OdrlReader, OdrlWriter, PolicyKind};
use policy_api::services::vocabulary::service::CoreVocabulary;
use serde_json::{json, Value};

use crate::support::pieces::TestPieces;

/// A space that asks for a person in charge and forbids training, and checks neither.
const PROFILE: &str = r#"
profile: { id: "https://example.org/commitments", version: 1.0.0 }
namespaces: { ex: "https://example.org/commitments/" }
terms:
  - { id: train, kind: action, enforcement: declarative }
  - { id: publishCard, kind: action, enforcement: declarative }
  - id: oversight
    kind: left_operand
    enforcement: declarative
    signature: { value_kind: iri, operators: [eq] }
  - id: ratio
    kind: left_operand
    enforcement: declarative
    signature: { datatype: "xsd:decimal", operators: [gt, lt] }
  - { id: unmeasured, kind: left_operand }
"#;

fn compiler() -> PolicyCompiler {
    let vocabulary = Vocabulary::core().with(&Vocabulary::read(PROFILE).unwrap());
    PolicyCompiler::new(
        TestPieces::extensions(),
        Arc::new(CoreVocabulary::new(vocabulary)),
    )
}

fn offer() -> OdrlPolicy {
    OdrlPolicy::new(PolicyKind::Offer).permit("odrl:use", vec![])
}

fn oversight() -> OdrlConstraint {
    OdrlConstraint::atomic("ex:oversight", "odrl:eq", "ex:person")
}

fn codes(policy: &OdrlPolicy) -> Vec<ViolationCode> {
    match compiler().compile(policy) {
        Ok(_) => Vec::new(),
        Err(found) => found.iter().map(|v| v.code).collect(),
    }
}

async fn read(rules: Value) -> OdrlPolicy {
    let mut document = rules;
    document["@type"] = json!("Offer");
    OdrlReader::read(&document).await.unwrap()
}

/// An obligation and a prohibition of declarative terms compile as commitments, not as rules.
#[test]
fn commitments_are_kept_apart_from_what_decides() {
    let policy = offer()
        .oblige("ex:publishCard", vec![])
        .oblige("odrl:use", vec![oversight()])
        .prohibit("ex:train", vec![]);
    let compiled = compiler().compile(&policy).unwrap();
    assert!(compiled.prohibitions().is_empty());
    let said: Vec<String> = compiled
        .commitments()
        .iter()
        .map(|c| c.to_string())
        .collect();
    assert_eq!(
        said,
        [
            "prohibition ex:train",
            "obligation ex:publishCard",
            "obligation odrl:use: ex:oversight odrl:eq ex:person",
        ]
    );
    assert_eq!(
        compiled.commitments()[0].kind(),
        CommitmentKind::Prohibition
    );
}

/// A purpose nobody can check is a commitment too: it is declarative in the core profile.
#[test]
fn a_prohibited_purpose_is_a_commitment() {
    let purpose = OdrlConstraint::atomic("odrl:purpose", "odrl:eq", "eunomia:MilitaryPurpose");
    let compiled = compiler()
        .compile(&offer().prohibit("odrl:use", vec![purpose]))
        .unwrap();
    assert_eq!(compiled.commitments().len(), 1);
}

/// A permission never depends on what nothing checks, by its action or by a condition.
#[test]
fn a_permission_cannot_depend_on_a_commitment() {
    let policy = OdrlPolicy::new(PolicyKind::Offer)
        .permit("odrl:use", vec![oversight()])
        .permit("ex:train", vec![]);
    assert_eq!(
        codes(&policy),
        vec![PolicyCodes::POLICY_TERM_DECLARATIVE; 2]
    );
}

/// An obligation of checked terms is refused: its signer would believe something checks it.
#[test]
fn an_obligation_needs_a_declarative_term() {
    assert_eq!(
        codes(&offer().oblige("odrl:use", vec![])),
        vec![PolicyCodes::POLICY_UNSUPPORTED]
    );
}

/// A term the profile says is checked, with no piece, is refused also in an obligation.
#[test]
fn an_unmarked_term_without_piece_is_still_refused() {
    let unmeasured = OdrlConstraint::atomic("ex:unmeasured", "odrl:eq", "x");
    assert_eq!(
        codes(&offer().oblige("ex:publishCard", vec![unmeasured])),
        vec![PolicyCodes::POLICY_TERM_NOT_COVERED]
    );
}

/// The signature of a declarative term is checked: its operators and the kind of its value.
#[test]
fn a_commitment_is_well_written() {
    let wrong = |operator: &str, value: &str| {
        offer().oblige(
            "odrl:use",
            vec![OdrlConstraint::atomic("ex:ratio", operator, value)],
        )
    };
    assert!(codes(&wrong("odrl:gt", "0.8")).is_empty());
    assert_eq!(
        codes(&wrong("odrl:eq", "0.8")),
        vec![PolicyCodes::POLICY_OPERATOR_NOT_FOR_TYPE]
    );
    assert_eq!(
        codes(&wrong("odrl:gt", "a lot")),
        vec![PolicyCodes::POLICY_BAD_RIGHT_OPERAND]
    );
}

/// Governance only grants and everything in it decides: no obligation and no commitment.
#[test]
fn governance_has_no_commitments() {
    let policy = OdrlPolicy::new(PolicyKind::Set)
        .permit("eunomia:discover", vec![oversight()])
        .oblige("ex:publishCard", vec![]);
    let found = compiler().governance("urn:d", &policy).unwrap_err();
    let mut codes: Vec<ViolationCode> = found.iter().map(|v| v.code).collect();
    codes.sort_by_key(|c| c.0);
    assert_eq!(
        codes,
        vec![
            PolicyCodes::POLICY_UNSUPPORTED,
            PolicyCodes::POLICY_TERM_DECLARATIVE
        ]
    );
}

/// A statement of a vocabulary nothing reads is refused wherever it is, never dropped.
#[tokio::test]
async fn what_nothing_understands_is_refused() {
    let use_if = |constraint: Value| json!({"action": "use", "constraint": [constraint]});
    let before = json!({"leftOperand": "dateTime", "operator": "lt", "rightOperand": "2030-01-01"});
    let mut united = before.clone();
    united["https://example.org/other#unit"] = json!("day");
    for rules in [
        json!({"permission": [{"action": "use", "https://example.org/other#limit": [before]}]}),
        json!({"permission": [use_if(united)]}),
        json!({"permission": [{"action": "use"}], "https://example.org/other#commitment": ["x"]}),
        json!({"permission": [{"action": "use", "constraints": [before]}]}),
        json!({"permission": [{"action": "use", "assignee": {
            "https://example.org/other#refinement": [before]}}]}),
        json!({"permission": [{"action": "use"}], "assignee": {"refinement": [before]}}),
    ] {
        let policy = read(rules.clone()).await;
        assert!(
            codes(&policy).contains(&PolicyCodes::POLICY_UNSUPPORTED),
            "{rules}"
        );
    }
}

/// Annotations of the whole policy limit nothing, so they pass.
#[tokio::test]
async fn annotations_of_the_policy_pass() {
    let policy = read(json!({
        "permission": [{"action": "use"}],
        "description": "open data",
        "http://purl.org/dc/terms/title": "Open data"
    }))
    .await;
    assert!(codes(&policy).is_empty());
}

/// Obligations and statements of other vocabularies come back as they were written.
#[tokio::test]
async fn obligations_round_trip() {
    let policy = read(json!({
        "permission": [{"action": "use", "https://example.org/other#limit": [{"@value": "x"}]}],
        "obligation": [{"action": "https://example.org/commitments/publishCard"}]
    }))
    .await;
    assert_eq!(policy.obligations.len(), 1);
    let again = OdrlReader::read(&OdrlWriter::write(&policy)).await.unwrap();
    assert_eq!(again, policy);
}
