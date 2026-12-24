//! Vocabulary: the core profile read as admitted keys, and the compiler refusing what it does
//! not admit.

use std::sync::Arc;

use policy_spi::compiled::PolicyCompiler;
use policy_spi::entities::codes::PolicyCodes;
use policy_spi::entities::Vocabulary;
use policy_spi::odrl::{OdrlConstraint, OdrlPolicy};
use policy_spi::services::vocabulary::service::CoreVocabulary;

use crate::support::pieces::TestPieces;

/// The core profile admits ODRL and eunomia terms by the keys the registry uses.
#[test]
fn the_core_profile_admits_its_terms() {
    let core = Vocabulary::core();
    assert!(core.admits_action("odrl:use"));
    assert!(core.admits_action("eunomia:discover"));
    assert!(core.admits_left_operand("eunomia:sinceAgreement"));
    assert!(core.admits_left_operand("odrl:purpose"));
    assert!(!core.admits_left_operand("odrl:spatial"));
    assert_eq!(
        core.version(),
        "https://w3id.org/eunomia/odrl/profile/eunomia@1.0.0"
    );
}

/// A piece the release links is still refused when the vocabulary does not admit its term.
#[test]
fn a_term_outside_the_vocabulary_is_refused() {
    let compiler = PolicyCompiler::new(
        TestPieces::extensions(),
        Arc::new(CoreVocabulary::new(Vocabulary::core())),
    );
    let policy = OdrlPolicy::agreement("urn:a", "urn:t", "did:web:p", "did:web:c").permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(
            "eunomia:offerOnly",
            "odrl:isAnyOf",
            "x",
        )],
    );
    let found = compiler.compile(&policy).unwrap_err();
    assert_eq!(
        found.iter().map(|v| v.code).collect::<Vec<_>>(),
        vec![PolicyCodes::POLICY_TERM_NOT_IN_VOCABULARY]
    );
}
