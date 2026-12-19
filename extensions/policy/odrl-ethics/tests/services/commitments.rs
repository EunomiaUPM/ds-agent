//! Ethical terms in offers: published, told with each decision and never deciding.

use std::sync::Arc;

use common::extensions::{ExtensionContext, ExtensionsConfig};
use policy_api::entities::codes::PolicyCodes;
use policy_api::entities::{
    EvalContextBuilder, PeerContext, PolicyFamily, PolicyPhase, TermKind, Vocabulary,
};
use policy_api::odrl::OdrlReader;
use policy_api::services::decision::DecisionRequest;
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use serde_json::{json, Value};

const ETH: &str = "https://w3id.org/hegel-odrl/ns/ethics/";

fn frozen() -> FrozenExtensions {
    FrozenExtensions::freeze(
        ExtensionContext::bare(),
        ExtensionsConfig::default(),
        |tables| Arc::new(PolicyEngine::new(tables)),
    )
    .expect("the package freezes with the core")
}

fn oversight() -> Value {
    json!({"leftOperand": format!("{ETH}humanOversight"), "operator": "eq",
           "rightOperand": format!("{ETH}humanInTheLoop")})
}

/// An offer that forbids training and asks for a model card and for a person in charge.
fn offer() -> Value {
    json!({
        "@type": "Offer", "@id": "urn:offer:1",
        "permission": [{"action": "use"}],
        "prohibition": [{"action": format!("{ETH}trainModel")}],
        "obligation": [
            {"action": "eth:publishModelCard"},
            {"action": "use", "constraint": [oversight()]}
        ]
    })
}

/// Every action and left operand of the profile is declarative, with a label to show, and the
/// concepts a left operand proposes exist.
#[test]
fn the_profile_is_complete() {
    let profile = Vocabulary::read(include_str!("../../profile.yaml")).unwrap();
    assert_eq!(profile.actions().count(), 14);
    assert_eq!(profile.left_operands().count(), 18);
    for key in profile.actions().chain(profile.left_operands()) {
        let term = profile.term(key).unwrap();
        assert!(profile.is_declarative(key), "{key}");
        assert!(term.label.is_some() && term.definition.is_some(), "{key}");
        for value in &term.values {
            assert_eq!(profile.term(value).unwrap().kind, TermKind::RightOperand);
        }
    }
    assert_eq!(profile.term("eth:humanOversight").unwrap().values.len(), 3);
}

/// The boot does not warn of terms that are meant not to be evaluated.
#[test]
fn declarative_terms_leave_no_notice() {
    let catalogue = frozen().catalogue;
    assert!(!catalogue
        .findings
        .iter()
        .any(|f| f.to_string().contains("eth:")));
}

/// The offer is served as if it asked nothing more, and the decision tells what was committed.
#[tokio::test]
async fn commitments_are_told_and_decide_nothing() {
    let frozen = frozen();
    let policy = OdrlReader::read(&offer()).await.unwrap();
    let compiled = frozen.compiler.compile(&policy).expect("compiles");
    let mut cx = EvalContextBuilder::new(chrono::Utc::now());
    cx.peer(PeerContext {
        id: "did:web:peer".into(),
        dataspace: None,
    });
    let decision = frozen
        .pdp
        .decide(&DecisionRequest {
            phase: PolicyPhase::ContractNegotiation,
            family: PolicyFamily::Contract,
            action: "odrl:use".into(),
            policies: vec![Arc::new(compiled)],
            context: cx.build(),
        })
        .await;
    assert!(decision.is_permit());
    assert_eq!(
        decision.commitments,
        [
            "prohibition eth:trainModel",
            "obligation eth:publishModelCard",
            "obligation odrl:use: eth:humanOversight odrl:eq eth:humanInTheLoop",
        ]
    );
}

/// As the condition of a permission, which the profile calls an anti-pattern, it is refused.
#[tokio::test]
async fn an_ethical_condition_of_a_permission_is_refused() {
    let offer = json!({"@type": "Offer", "permission": [
        {"action": "use", "constraint": [oversight()]}]});
    let policy = OdrlReader::read(&offer).await.unwrap();
    let found = frozen().compiler.compile(&policy).unwrap_err();
    assert_eq!(
        found.iter().next().unwrap().code,
        PolicyCodes::POLICY_TERM_DECLARATIVE
    );
}

/// The vocabulary an agreement records names the core profile and this one, with versions.
#[test]
fn agreements_record_both_profiles() {
    assert_eq!(
        frozen().compiler.vocabulary_version(),
        "https://w3id.org/eunomia/odrl/profile/eunomia@1.0.0 \
         https://w3id.org/hegel-odrl/profile/v1/@1.0.0-draft"
    );
}
