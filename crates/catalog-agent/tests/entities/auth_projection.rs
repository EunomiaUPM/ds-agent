//! AuthProjection: the credential types a governance chain asks of a peer.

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
