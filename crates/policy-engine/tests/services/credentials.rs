//! Governance over the peer's verified credentials, with the core pieces and a connector that
//! knows them: `eq` and `isAnyOf` over the set held.

use std::sync::Arc;

use common_access::facades::catalog::Capability;
use common_extensions::{ExtensionContext, ExtensionsConfig, Freezer};
use policy_api::compiled::{CompiledGovernance, PolicyCompiler};
use policy_api::entities::Vocabulary;
use policy_api::entities::{
    ContextPart, Decision, EvalContextBuilder, PeerContext, VerifiedCredential,
};
use policy_api::extensions::PolicyExtensions;
use policy_api::odrl::{OdrlConstraint, OdrlPolicy, PolicyKind, RightOperand, Vocab};
use policy_api::services::decision::PolicyDecisionPointTrait;
use policy_api::services::vocabulary::service::CoreVocabulary;
use policy_engine::PolicyEngine;

const MEMBER: &str = "gx:Member";
const ISO: &str = "eunomia:Iso27001";

struct Fixture {
    extensions: Arc<PolicyExtensions>,
}

impl Fixture {
    fn new() -> Self {
        let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
        let extensions = Arc::new(PolicyExtensions::freeze(&mut freezer));
        freezer.finish().expect("core pieces freeze");
        Self { extensions }
    }

    fn compiler(&self) -> PolicyCompiler {
        PolicyCompiler::new(
            self.extensions.clone(),
            Arc::new(CoreVocabulary::new(Vocabulary::core())),
        )
        .knowing(ContextPart::Credentials)
    }

    /// Negotiation granted to whoever meets `constraints`.
    fn negotiate(&self, constraints: Vec<OdrlConstraint>) -> Arc<CompiledGovernance> {
        let policy = OdrlPolicy::new(PolicyKind::Set).permit("eunomia:negotiate", constraints);
        Arc::new(
            self.compiler()
                .governance("urn:dataset:1", &policy)
                .expect("compiles"),
        )
    }

    async fn decide(&self, governance: Arc<CompiledGovernance>, held: &[&str]) -> Decision {
        let mut cx = Self::peer();
        cx.credentials(
            held.iter()
                .map(|t| VerifiedCredential::of_type(*t))
                .collect(),
        );
        self.decide_with(governance, cx).await
    }

    fn peer() -> EvalContextBuilder {
        let mut cx = EvalContextBuilder::new(chrono::Utc::now());
        cx.peer(PeerContext {
            id: "did:web:c".into(),
            dataspace: None,
        });
        cx
    }

    async fn decide_with(
        &self,
        governance: Arc<CompiledGovernance>,
        cx: EvalContextBuilder,
    ) -> Decision {
        let request = CompiledGovernance::request(&[governance], Capability::Negotiate, cx.build());
        PolicyEngine::new(self.extensions.clone())
            .decide(&request)
            .await
    }
}

fn holds(credential: &str) -> OdrlConstraint {
    OdrlConstraint::atomic("eunomia:credentialType", "odrl:eq", credential)
}

fn holds_any(credentials: &[&str]) -> OdrlConstraint {
    OdrlConstraint::Atomic {
        left_operand: Vocab::iri("eunomia:credentialType"),
        operator: Vocab::iri("odrl:isAnyOf"),
        right_operand: RightOperand::List(
            credentials
                .iter()
                .map(|c| RightOperand::Iri(c.to_string()))
                .collect(),
        ),
        unsupported: Vec::new(),
    }
}

/// `eq` holds when one of the credentials held is of that type.
#[tokio::test]
async fn a_holder_of_the_credential_is_granted() {
    let fx = Fixture::new();
    let d = fx
        .decide(fx.negotiate(vec![holds(MEMBER)]), &[ISO, MEMBER])
        .await;
    assert!(d.is_permit());
}

/// Without that credential the grant is denied, and it is a denial, not an unknown.
#[tokio::test]
async fn a_peer_without_it_is_denied() {
    let fx = Fixture::new();
    let d = fx.decide(fx.negotiate(vec![holds(MEMBER)]), &[ISO]).await;
    assert!(!d.is_permit());
    assert!(d.unknown.is_empty());
}

/// A peer that holds no credential is denied too, not left unknown.
#[tokio::test]
async fn holding_none_is_a_denial() {
    let fx = Fixture::new();
    let d = fx.decide(fx.negotiate(vec![holds(MEMBER)]), &[]).await;
    assert!(!d.is_permit());
    assert!(d.unknown.is_empty());
}

/// Two `eq` in one rule ask for both credentials: no contradiction, both needed.
#[tokio::test]
async fn two_credentials_in_a_rule_are_both_needed() {
    let fx = Fixture::new();
    let both = fx.negotiate(vec![holds(MEMBER), holds(ISO)]);
    assert!(fx.decide(both.clone(), &[MEMBER, ISO]).await.is_permit());
    assert!(!fx.decide(both, &[MEMBER]).await.is_permit());
}

/// `isAnyOf` holds with any one of the listed credentials.
#[tokio::test]
async fn any_of_the_listed_credentials_is_enough() {
    let fx = Fixture::new();
    let any = fx.negotiate(vec![holds_any(&[MEMBER, ISO])]);
    assert!(fx.decide(any.clone(), &[ISO]).await.is_permit());
    assert!(!fx.decide(any, &["gx:Other"]).await.is_permit());
}

/// Governance nobody filled the credentials for denies at negotiation: no later phase asks it.
#[tokio::test]
async fn governance_never_leaves_a_term_pending() {
    let fx = Fixture::new();
    let d = fx
        .decide_with(fx.negotiate(vec![holds(MEMBER)]), Fixture::peer())
        .await;
    assert!(!d.is_permit());
    assert_eq!(d.pending, ["eunomia:credentialType"]);
}
