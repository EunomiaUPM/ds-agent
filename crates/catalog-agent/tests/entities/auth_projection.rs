//! AuthProjection: the credential types a governance chain may look at, which auth asks a peer for.

use catalog_agent::entities::auth_projection::AuthProjection;
use catalog_agent::entities::governance::GovernancePolicy;
use serde_json::{json, Value};

fn policy(content: Value) -> GovernancePolicy {
    GovernancePolicy {
        resource_id: "urn:dataset:1".into(),
        content,
        version: 1,
        updated_at: chrono::Utc::now(),
    }
}

/// Credential types are gathered across the chain, nested `and` included, without duplicates.
#[test]
fn requirements_are_gathered_across_the_chain() {
    let dataset = policy(
        json!({"permission": [{"action": "eunomia:discover", "constraint": [
            {"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": "Iso27001"},
            {"leftOperand": "eunomia:participant", "operator": "eq", "rightOperand": "did:web:lab"}
        ]}]}),
    );
    let catalog = policy(
        json!({"permission": [{"action": "eunomia:discover", "constraint": [
            {"and": [{"leftOperand": "eunomia:credentialType", "operator": "isAnyOf",
                      "rightOperand": ["Membership", "Iso27001"]}]}
        ]}]}),
    );

    assert_eq!(
        AuthProjection::requirements_of(&[dataset, catalog]),
        vec!["Iso27001".to_string(), "Membership".to_string()]
    );
}

/// A chain without credential constraints asks nothing of auth.
#[test]
fn a_chain_without_credentials_projects_nothing() {
    let only_peer = policy(
        json!({"permission": [{"action": "eunomia:discover", "constraint": [
            {"leftOperand": "eunomia:participant", "operator": "eq", "rightOperand": "did:web:lab"}
        ]}]}),
    );
    assert!(AuthProjection::requirements_of(&[only_peer]).is_empty());
}

/// Alternatives under `or` and `xone`, and refinements, are asked too: the peer may hold either.
#[test]
fn alternatives_and_refinements_are_asked_too() {
    let policy = policy(json!({"permission": [{
        "action": {"rdf:value": "eunomia:negotiate", "refinement": [
            {"leftOperand": "eunomia:credentialType", "operator": "odrl:eq", "rightOperand": "Researcher"}
        ]},
        "constraint": [{"or": [
            {"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": {"@id": "gx:Member"}},
            {"xone": [{"leftOperand": "https://w3id.org/eunomia#credentialType", "operator": "eq",
                       "rightOperand": "Iso27001"}]}
        ]}]
    }]}));
    assert_eq!(
        AuthProjection::requirements_of(&[policy]),
        vec![
            "Iso27001".to_string(),
            "Researcher".to_string(),
            "gx:Member".to_string()
        ]
    );
}

/// A credential the peer must not hold is nothing to ask for.
#[test]
fn credentials_ruled_out_are_not_asked() {
    let policy = policy(
        json!({"permission": [{"action": "eunomia:negotiate", "constraint": [
            {"leftOperand": "eunomia:credentialType", "operator": "neq", "rightOperand": "Revoked"},
            {"leftOperand": "eunomia:credentialType", "operator": "isNoneOf", "rightOperand": ["Banned"]}
        ]}]}),
    );
    assert!(AuthProjection::requirements_of(&[policy]).is_empty());
}

/// Credentials whose claims are looked into (OVC) are asked too, on a rule or on its assignee.
#[test]
fn credentials_of_claim_conditions_are_asked() {
    let claim = |subject_type: &str| {
        json!([{"ovc:leftOperand": "$.credentialSubject.id", "operator": "eq",
                "rightOperand": "x", "ovc:credentialSubjectType": subject_type}])
    };
    let policy = policy(json!({"permission": [
        {"action": "eunomia:discover", "ovc:constraint": claim("gx:LegalParticipant")},
        {"action": "eunomia:discover", "assignee": {
            "https://w3id.org/gaia-x/ovc/1/refinement": [{
                "https://w3id.org/gaia-x/ovc/1/credentialSubjectType": "gx:ServiceOffering"}]}}
    ]}));
    assert_eq!(
        AuthProjection::requirements_of(&[policy]),
        vec![
            "gx:LegalParticipant".to_string(),
            "gx:ServiceOffering".to_string()
        ]
    );
}
