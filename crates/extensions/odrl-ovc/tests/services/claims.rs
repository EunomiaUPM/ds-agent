//! Offers with the profile's constraints, from JSON-LD to the decision, for peers whose
//! credentials come from a test source.

use std::sync::Arc;

use common::extensions::{ExtensionContext, ExtensionsConfig};
use common::validation::ViolationCode;
use policy_api::compiled::CompiledPolicy;
use policy_api::entities::codes::PolicyCodes;
use policy_api::entities::{
    Decision, EvalContextBuilder, PeerContext, PolicyFamily, PolicyPhase, VerifiedCredential,
};
use policy_api::odrl::OdrlReader;
use policy_api::services::credentials::MockPeerCredentialsTrait;
use policy_api::services::decision::DecisionRequest;
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use serde_json::{json, Value};

const OVC: &str = "https://w3id.org/gaia-x/ovc/1/";
const REGION: &str = "$.credentialSubject.gx:legalAddress.gx:countrySubdivisionCode";

fn frozen() -> FrozenExtensions {
    FrozenExtensions::freeze(
        ExtensionContext::bare(),
        ExtensionsConfig::default(),
        |tables| Arc::new(PolicyEngine::new(tables)),
    )
    .expect("the package freezes with the core")
}

fn knowing_claims() -> FrozenExtensions {
    frozen().with_claims(Arc::new(MockPeerCredentialsTrait::new()))
}

fn claim(path: &str, operator: &str, value: Value) -> Value {
    json!({
        "ovc:leftOperand": path, "ovc:credentialSubjectType": "gx:LegalParticipant",
        "operator": operator, "rightOperand": value
    })
}

fn permit(members: Value) -> Value {
    let mut rule = json!({"action": "use"});
    for (name, value) in members.as_object().unwrap() {
        rule[name] = value.clone();
    }
    json!({"@type": "Offer", "@id": "urn:offer:1", "permission": [rule]})
}

async fn compile(
    frozen: &FrozenExtensions,
    offer: Value,
) -> Result<CompiledPolicy, Vec<(ViolationCode, String)>> {
    let policy = OdrlReader::read(&offer).await.unwrap();
    frozen.compiler.compile(&policy).map_err(|found| {
        found
            .iter()
            .map(|v| (v.code, v.message.to_string()))
            .collect()
    })
}

/// A legal participant whose address is in `region`.
fn participant(region: &str) -> VerifiedCredential {
    VerifiedCredential {
        types: vec!["gx:LegalParticipant".into()],
        claims: Some(json!({"credentialSubject": {
            "id": "did:web:peer", "employees": 12,
            "gx:legalAddress": {"gx:countrySubdivisionCode": region}
        }})),
    }
}

async fn decide(offer: Value, held: Vec<VerifiedCredential>) -> Decision {
    let frozen = knowing_claims();
    let policy = compile(&frozen, offer).await.expect("compiles");
    let mut cx = EvalContextBuilder::new(chrono::Utc::now());
    cx.peer(PeerContext {
        id: "did:web:peer".into(),
        dataspace: None,
    });
    cx.credentials(held);
    let request = DecisionRequest {
        phase: PolicyPhase::ContractNegotiation,
        family: PolicyFamily::Contract,
        action: "odrl:use".into(),
        policies: vec![Arc::new(policy)],
        context: cx.build(),
    };
    frozen.pdp.decide(&request).await
}

/// The package is in the catalogue with its version, its two forms and its profile.
#[test]
fn the_package_is_listed() {
    let catalogue = frozen().catalogue;
    assert_eq!(catalogue.packages.len(), 1);
    assert_eq!(catalogue.packages[0].name, "odrl-ovc");
    let of = |point: &str| -> Vec<&str> {
        catalogue
            .entries
            .iter()
            .filter(|e| e.point == point)
            .map(|e| e.key.as_str())
            .collect()
    };
    assert_eq!(
        of("policy.constraint_form"),
        ["ovc:constraint", "ovc:refinement"]
    );
    assert_eq!(of("policy.vocabulary"), ["eunomia", "ovc"]);
}

/// The profile's sample: a participant of one of two regions is served, any other is not.
#[tokio::test]
async fn a_claim_decides_who_is_served() {
    let offer = permit(json!({"ovc:constraint": [
        claim(REGION, "isAnyOf", json!(["FR-HDF", "BE-BRU"]))]}));
    assert!(decide(offer.clone(), vec![participant("BE-BRU")])
        .await
        .is_permit());
    let denied = decide(offer, vec![participant("ES-MD")]).await;
    assert!(!denied.is_permit());
    assert!(denied.reasons[0].message.contains(REGION), "{denied:?}");
}

/// The full IRIs of the profile and a refined assignee, as its examples write it, ask the same.
#[tokio::test]
async fn both_ways_of_writing_it_decide_the_same() {
    let by_iri = json!({
        format!("{OVC}leftOperand"): REGION,
        format!("{OVC}credentialSubjectType"): "gx:LegalParticipant",
        "operator": "http://www.w3.org/ns/odrl/2/eq", "rightOperand": "BE-BRU"
    });
    for offer in [
        permit(json!({format!("{OVC}constraint"): [by_iri.clone()]})),
        permit(json!({"assignee": {format!("{OVC}refinement"): [by_iri]}})),
    ] {
        assert!(decide(offer.clone(), vec![participant("BE-BRU")])
            .await
            .is_permit());
        assert!(!decide(offer, vec![participant("ES-MD")]).await.is_permit());
    }
}

/// Without the credential, or knowing only its type, nothing is permitted: not even by `neq`.
#[tokio::test]
async fn a_claim_not_shown_denies() {
    for operator in ["eq", "neq"] {
        let offer = permit(json!({"ovc:constraint": [claim(REGION, operator, json!("ES-MD"))]}));
        for held in [
            vec![],
            vec![VerifiedCredential::of_type("gx:Membership")],
            vec![VerifiedCredential::of_type("gx:LegalParticipant")],
        ] {
            let decision = decide(offer.clone(), held).await;
            assert!(!decision.is_permit());
            assert_eq!(decision.unknown.len(), 1, "{decision:?}");
        }
    }
}

/// Not showing the credential does not get around a prohibition that looks into it.
#[tokio::test]
async fn a_prohibition_is_not_avoided_by_hiding_the_claim() {
    let mut offer = permit(json!({}));
    offer["prohibition"] = json!([{"action": "use", "ovc:constraint": [
        claim(REGION, "eq", json!("ES-MD"))]}]);
    assert!(decide(offer.clone(), vec![participant("BE-BRU")])
        .await
        .is_permit());
    assert!(!decide(offer.clone(), vec![participant("ES-MD")])
        .await
        .is_permit());
    assert!(!decide(offer, vec![]).await.is_permit());
}

/// A number is compared as a number, written as one or as the text DSP carries.
#[tokio::test]
async fn numbers_have_an_order() {
    let more_than = |n: Value| {
        permit(json!({"ovc:constraint": [claim("$.credentialSubject.employees", "gt", n)]}))
    };
    for (least, permitted) in [
        (json!(9), true),
        (json!("9"), true),
        (json!(12), false),
        (json!("100"), false),
    ] {
        let decision = decide(more_than(least.clone()), vec![participant("BE-BRU")]).await;
        assert_eq!(decision.is_permit(), permitted, "{least}");
    }
}

/// A type known only from the subject of the credential counts too.
#[tokio::test]
async fn the_type_may_be_the_subjects() {
    let mut credential = participant("BE-BRU");
    credential.types = vec!["VerifiableCredential".into()];
    credential.claims.as_mut().unwrap()["credentialSubject"]["type"] = json!("gx:LegalParticipant");
    let offer = permit(json!({"ovc:constraint": [claim(REGION, "eq", json!("BE-BRU"))]}));
    assert!(decide(offer, vec![credential]).await.is_permit());
}

/// Until auth reports claims, such an offer is refused when it is saved, and the reason says why.
#[tokio::test]
async fn without_a_source_of_claims_it_cannot_be_saved() {
    let offer = permit(json!({"ovc:constraint": [claim(REGION, "eq", json!("BE-BRU"))]}));
    for frozen in [
        frozen(),
        frozen().with_credentials(Arc::new(MockPeerCredentialsTrait::new())),
    ] {
        let found = compile(&frozen, offer.clone()).await.unwrap_err();
        assert_eq!(found[0].0, PolicyCodes::POLICY_OPERAND_UNAVAILABLE);
        assert!(found[0].1.contains("auth"), "{found:?}");
    }
}

/// A constraint that lacks a member, has an unknown one or a bad path is malformed.
#[tokio::test]
async fn a_badly_written_constraint_is_refused() {
    let good = claim(REGION, "eq", json!("BE-BRU"));
    let without = |member: &str| {
        let mut bad = good.clone();
        bad.as_object_mut().unwrap().remove(member);
        bad
    };
    let mut unknown = good.clone();
    unknown["ovc:issuer"] = json!("did:web:other");
    let frozen = knowing_claims();
    for bad in [
        without("ovc:leftOperand"),
        without("ovc:credentialSubjectType"),
        without("operator"),
        without("rightOperand"),
        unknown,
        claim("$..id", "eq", json!("x")),
    ] {
        let offer = permit(json!({"ovc:constraint": [bad.clone()]}));
        let found = compile(&frozen, offer).await.unwrap_err();
        assert_eq!(found[0].0, PolicyCodes::POLICY_MALFORMED, "{bad}");
    }
}

/// A compiled OVC constraint round-trips through JSONB and reconstructs its evaluator via `bind`.
#[tokio::test]
async fn compiled_ovc_plan_round_trips_through_json_and_evaluates() {
    let frozen = knowing_claims();
    let offer = permit(json!({
        "ovc:constraint": [claim(REGION, "isAnyOf", json!(["BE-BRU", "ES-MD"]))]
    }));
    let compiled = compile(&frozen, offer).await.expect("compiles");
    let raw = serde_json::to_value(&compiled).expect("serializes");
    let restored: CompiledPolicy = serde_json::from_value(raw).expect("deserializes");

    let mut cx = EvalContextBuilder::new(chrono::Utc::now());
    cx.peer(PeerContext {
        id: "did:web:peer".into(),
        dataspace: None,
    });
    cx.credentials(vec![participant("ES-MD")]);
    let request = DecisionRequest {
        phase: PolicyPhase::DataAccess,
        family: PolicyFamily::Contract,
        action: PolicyPhase::DataAccess.action().to_string(),
        policies: vec![Arc::new(restored)],
        context: cx.build(),
    };
    let decision = frozen.pdp.decide(&request).await;
    assert!(decision.is_permit(), "{decision:?}");
}
