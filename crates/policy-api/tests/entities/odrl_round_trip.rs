//! JSON-LD to `OdrlPolicy` and back, with the contexts the agents send.

use policy_api::odrl::{
    OdrlConstraint, OdrlPolicy, OdrlReader, OdrlWriter, PolicyKind, RightOperand, Vocab,
};
use serde_json::json;

fn until_2027() -> OdrlPolicy {
    OdrlPolicy::agreement(
        "urn:agreement:1",
        "urn:dataset:1",
        "did:web:provider",
        "did:web:consumer",
    )
    .permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "odrl:dateTime",
            "odrl:lt",
            "2027-01-01",
        )],
    )
}

/// What the writer emits reads back as the same policy.
#[tokio::test]
async fn written_policy_reads_back_unchanged() {
    let policy = until_2027();
    let read = OdrlReader::read(&OdrlWriter::write(&policy)).await.unwrap();
    assert_eq!(read, policy);
}

/// The TCK's agreements have no type or context; as an agreement they read as `use`.
#[tokio::test]
async fn tck_agreement_reads_as_use() {
    let tck = json!({
        "@type": "Agreement",
        "@id": "urn:agreement:tck-1",
        "target": "urn:dataset:1",
        "permission": [{ "action": "use", "target": "urn:dataset:1" }]
    });
    let policy = OdrlReader::read(&tck).await.unwrap();
    assert_eq!(policy.kind, PolicyKind::Agreement);
    assert_eq!(policy.permissions.len(), 1);
    assert_eq!(policy.permissions[0].action, Vocab::iri(Vocab::USE));
    assert_eq!(
        policy.permissions[0].target.as_deref(),
        Some("urn:dataset:1")
    );
    assert!(policy.unsupported.is_empty());
}

/// An offer in DSP's ODRL profile, which DSP messages import, reads the same way.
#[tokio::test]
async fn dsp_offer_reads() {
    let offer = json!({
        "@context": "https://w3id.org/dspace/2025/1/odrl-profile.jsonld",
        "@type": "Offer",
        "@id": "urn:offer:1",
        "permission": [{
            "action": "use",
            "constraint": [{ "leftOperand": "odrl:dateTime", "operator": "lt", "rightOperand": "2027-01-01" }]
        }]
    });
    let policy = OdrlReader::read(&offer).await.unwrap();
    assert_eq!(policy.kind, PolicyKind::Offer);
    let OdrlConstraint::Atomic {
        left_operand,
        operator,
        right_operand,
        ..
    } = &policy.permissions[0].constraints[0]
    else {
        panic!("an atomic constraint");
    };
    assert_eq!(left_operand, &Vocab::iri(Vocab::DATE_TIME));
    assert_eq!(operator, &Vocab::odrl("lt"));
    assert!(matches!(right_operand, RightOperand::Literal { .. }));
}

/// `and` and `or` nest, and terms outside the subset are kept by name.
#[tokio::test]
async fn logical_constraints_and_unsupported_terms_are_kept() {
    let policy = json!({
        "@context": "http://www.w3.org/ns/odrl.jsonld",
        "@type": "Set",
        "uid": "urn:set:1",
        "permission": [{
            "action": "use",
            "duty": [{ "action": "compensate" }],
            "constraint": [{ "or": [
                { "leftOperand": "dateTime", "operator": "lt", "rightOperand": "2027-01-01" },
                { "leftOperand": "dateTime", "operator": "gt", "rightOperand": "2030-01-01" }
            ]}]
        }]
    });
    let policy = OdrlReader::read(&policy).await.unwrap();
    assert!(
        matches!(&policy.permissions[0].constraints[0], OdrlConstraint::Or(items) if items.len() == 2)
    );
    assert_eq!(policy.permissions[0].unsupported, vec![Vocab::odrl("duty")]);
}

/// A document with no ODRL policy in it is refused.
#[tokio::test]
async fn non_policy_is_refused() {
    assert!(OdrlReader::read(&json!({ "@type": "Dataset" }))
        .await
        .is_err());
}
