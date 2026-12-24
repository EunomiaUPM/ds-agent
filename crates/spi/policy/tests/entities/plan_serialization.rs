//! Serializable compiled plans, engine-agnostic envelopes, policy group helpers, and cached PIPs.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use policy_spi::compiled::{CompiledPolicy, CustomEnginePlan, PolicyCompiler};
use policy_spi::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, ContextPart, NewCompiledPolicyGroup, PolicyFamily,
    PolicyGroupStatus, VerifiedCredential, Vocabulary,
};
use policy_spi::odrl::{OdrlConstraint, OdrlPolicy, PolicyKind};
use policy_spi::services::compiler::PolicyCompilerTrait;
use policy_spi::services::credentials::{
    CachedPeerCredentials, MockPeerCredentialsTrait, PeerCredentialsTrait,
};
use policy_spi::services::vocabulary::service::CoreVocabulary;
use ymir_core::errors::Errors;

use crate::support::pieces::TestPieces;

/// A compiled contract plan round-trips through JSON preserving typed values and header needs.
#[test]
fn compiled_plan_round_trips_through_json_without_loss() {
    let compiler = PolicyCompiler::new(
        TestPieces::extensions(),
        Arc::new(CoreVocabulary::new(Vocabulary::core())),
    )
    .knowing(ContextPart::Credentials);
    let policy = OdrlPolicy::agreement("urn:agreement:1", "urn:dataset:1", "did:p", "did:c")
        .permit(
            "odrl:use",
            vec![
                OdrlConstraint::atomic("odrl:count", "odrl:lteq", 5),
                OdrlConstraint::atomic("odrl:dateTime", "odrl:lt", "2028-06-01T00:00:00Z"),
                OdrlConstraint::atomic("eunomia:sinceAgreement", "odrl:lt", "P30D"),
                OdrlConstraint::atomic("eunomia:credentialType", "odrl:eq", "gx:LegalParticipant"),
            ],
        )
        .prohibit(
            "odrl:use",
            vec![OdrlConstraint::atomic(
                "odrl:purpose",
                "odrl:eq",
                "eunomia:MilitaryPurpose",
            )],
        );

    let compiled = compiler.compile_contract(&policy).expect("compiles");
    assert_eq!(compiled.usage_limit(), Some(5));
    assert!(compiled.counts_uses());
    assert!(compiled.per_access());
    assert!(compiled.required_parts().contains(&ContextPart::Usage));
    assert!(compiled
        .required_parts()
        .contains(&ContextPart::Credentials));
    assert_eq!(compiled.state_keys(), &["uses".to_string()]);
    assert_eq!(compiled.commitments().len(), 1);

    let json = serde_json::to_value(&compiled).expect("serializes");
    let restored: CompiledPolicy = serde_json::from_value(json).expect("deserializes");
    assert_eq!(restored, compiled);

    let signed: DateTime<Utc> = "2028-01-01T00:00:00Z".parse().unwrap();
    assert_eq!(restored.valid_until(signed), compiled.valid_until(signed));
}

/// An alternative PDP engine can wrap a custom payload while exposing the canonical header.
#[test]
fn custom_engine_plan_exposes_canonical_header_and_round_trips() {
    let until: DateTime<Utc> = "2029-01-01T00:00:00Z".parse().unwrap();
    let plan = CompiledPolicy::for_engine(CustomEnginePlan {
        id: "urn:agreement:opa-1".into(),
        engine: "opa-rego/v1".into(),
        kind: PolicyKind::Agreement,
        per_access: true,
        required_parts: vec![ContextPart::Peer, ContextPart::Usage],
        state_keys: vec!["uses".into()],
        usage_limit: Some(25),
        fixed_valid_until: Some(until),
        commitments: Vec::new(),
        payload: serde_json::json!({"package": "dataspace.authz", "allow_rule": "allow"}),
    });

    let json = serde_json::to_value(&plan).unwrap();
    let restored: CompiledPolicy = serde_json::from_value(json).unwrap();
    assert_eq!(restored.engine(), "opa-rego/v1");
    assert_eq!(restored.usage_limit(), Some(25));
    assert!(restored.counts_uses());
    assert_eq!(restored.valid_until(Utc::now()), Some(until));
    assert_eq!(
        restored.custom_payload().unwrap()["package"],
        "dataspace.authz"
    );
}

/// Group helpers derive credential needs, state keys, and initial `runtime_state` from plans.
#[test]
fn policy_group_tracks_required_pips_and_initial_runtime_state() {
    let compiler = TestPieces::compiler();
    let policy = OdrlPolicy::agreement("urn:agreement:2", "urn:dataset:1", "did:p", "did:c")
        .permit(
            "odrl:use",
            vec![OdrlConstraint::atomic("odrl:count", "odrl:lteq", 3)],
        );
    let plan = Arc::new(compiler.compile_contract(&policy).unwrap());
    let state = NewCompiledPolicyGroup::initial_runtime_state(std::slice::from_ref(&plan));
    assert_eq!(state, serde_json::json!({"uses": 0, "usage_limit": 3}));

    let now = Utc::now();
    let group = CompiledPolicyGroup {
        group_id: CompiledPolicyGroup::agreement_group_id("urn:agreement:2"),
        family: PolicyFamily::Contract,
        status: PolicyGroupStatus::Active,
        assigner: Some("did:p".into()),
        assignee: Some("did:c".into()),
        signed_at: Some(now),
        valid_from: Some(now - TimeDelta::seconds(5)),
        valid_until: Some(now + TimeDelta::hours(1)),
        runtime_state: state,
        version: 1,
        updated_at: now,
        policies: vec![CompiledPolicyItem {
            seq: 0,
            source_id: "urn:agreement:2".into(),
            engine: plan.engine().to_string(),
            plan,
        }],
    };
    assert!(!group.requires_credentials());
    assert!(group.uses_state("uses"));
    assert_eq!(group.usage_limit(), Some(3));
    assert_eq!(group.current_uses(), 0);
    assert!(group.holds_at(now));
}

/// `CachedPeerCredentials` serves cached hits within TTL and never caches failures.
#[tokio::test]
async fn cached_peer_credentials_caches_hits_and_skips_errors() {
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_inner = calls.clone();
    let mut inner = MockPeerCredentialsTrait::new();
    inner.expect_credentials().returning(move |did| {
        let n = calls_inner.fetch_add(1, Ordering::SeqCst);
        if did == "did:broken" && n == 0 {
            Err(Errors::crazy("auth temporarily unreachable"))
        } else {
            Ok(vec![VerifiedCredential::of_type("gx:LegalParticipant")])
        }
    });

    let cached = CachedPeerCredentials::new(Arc::new(inner), Duration::from_secs(30));
    assert!(cached.credentials("did:broken").await.is_err());
    // Error was not cached: next call reaches inner and succeeds.
    assert_eq!(cached.credentials("did:broken").await.unwrap().len(), 1);
    // Subsequent hit within TTL does not call inner again.
    assert_eq!(cached.credentials("did:broken").await.unwrap().len(), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
