//! Members see the dataset, certified members negotiate it and the lab negotiates it as an
//! exception; the gold offer asks for the certificate too. Core pieces, test credential source.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use common_access::facades::catalog::Capability;
use common_extensions::{ExtensionContext, ExtensionsConfig};
use policy_api::compiled::{CompiledGovernance, CompiledPolicy};
use policy_api::entities::{
    AgreementContext, Decision, EvalContextBuilder, PeerContext, PolicyFamily, PolicyPhase,
    VerifiedCredential,
};
use policy_api::odrl::OdrlReader;
use policy_api::services::credentials::PeerCredentialsTrait;
use policy_api::services::decision::DecisionRequest;
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use serde_json::{json, Value};
use ymir_core::errors::{Errors, Outcome};

const MEMBER: &str = "gx:LegalParticipant";
const ISO: &str = "eunomia:Iso27001";
const UNIVERSITY: &str = "did:web:university";
const LAB: &str = "did:web:lab.upm.es";
const STRANGER: &str = "did:web:stranger";

/// The credentials each participant holds now; a participant marked down fails to answer.
#[derive(Default)]
struct TestCredentials {
    held: Mutex<HashMap<String, Vec<VerifiedCredential>>>,
    down: Mutex<bool>,
}

impl TestCredentials {
    fn issue(&self, participant: &str, types: &[&str]) {
        let types = types
            .iter()
            .map(|t| VerifiedCredential::of_type(*t))
            .collect();
        self.held
            .lock()
            .unwrap()
            .insert(participant.to_string(), types);
    }

    fn fail(&self) {
        *self.down.lock().unwrap() = true;
    }
}

#[async_trait::async_trait]
impl PeerCredentialsTrait for TestCredentials {
    async fn credentials(&self, participant_id: &str) -> Outcome<Vec<VerifiedCredential>> {
        if *self.down.lock().unwrap() {
            return Err(Errors::crazy("auth does not answer"));
        }
        let held = self.held.lock().unwrap();
        Ok(held.get(participant_id).cloned().unwrap_or_default())
    }
}

struct Scenario {
    credentials: Arc<TestCredentials>,
    extensions: FrozenExtensions,
    governance: Arc<CompiledGovernance>,
    gold: Arc<CompiledPolicy>,
}

impl Scenario {
    async fn new() -> Self {
        let credentials = Arc::new(TestCredentials::default());
        credentials.issue(UNIVERSITY, &[MEMBER, ISO]);
        let extensions = FrozenExtensions::freeze(
            ExtensionContext::bare(),
            ExtensionsConfig::default(),
            |tables| Arc::new(PolicyEngine::new(tables)),
        )
        .expect("core pieces freeze")
        .with_credentials(credentials.clone());
        let governance = OdrlReader::read(&Self::governance()).await.expect("reads");
        let governance = extensions
            .compiler
            .governance("urn:dataset:consumption", &governance)
            .expect("governance compiles");
        let gold = OdrlReader::read(&Self::gold()).await.expect("reads");
        let gold = extensions.compiler.compile(&gold).expect("gold compiles");
        Self {
            credentials,
            extensions,
            governance: Arc::new(governance),
            gold: Arc::new(gold),
        }
    }

    fn governance() -> Value {
        json!({
            "@id": "urn:dataset:consumption:governance",
            "@type": "Set",
            "target": "urn:dataset:consumption",
            "permission": [
                {"action": "eunomia:discover", "constraint": [
                    {"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": MEMBER}
                ]},
                {"action": "eunomia:negotiate", "constraint": [
                    {"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": MEMBER},
                    {"leftOperand": "eunomia:credentialType", "operator": "isAnyOf",
                     "rightOperand": [ISO, "eunomia:ENS"]}
                ]},
                {"action": "eunomia:negotiate", "constraint": [
                    {"leftOperand": "eunomia:participant", "operator": "isAnyOf",
                     "rightOperand": [{"@id": LAB}]}
                ]}
            ]
        })
    }

    /// Use, for holders of the certificate.
    fn gold() -> Value {
        json!({
            "@id": "urn:offer:gold",
            "@type": "Offer",
            "assigner": "did:web:provider",
            "target": "urn:dataset:consumption",
            "permission": [{"action": "use", "constraint": [
                {"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": ISO}
            ]}]
        })
    }

    async fn governed(&self, capability: Capability, peer: &str) -> bool {
        let mut cx = EvalContextBuilder::new(chrono::Utc::now());
        cx.peer(PeerContext {
            id: peer.to_string(),
            dataspace: None,
        });
        self.extensions.credentials.fill(&mut cx).await;
        let chain = [self.governance.clone()];
        let request = CompiledGovernance::request(&chain, capability, cx.build());
        self.extensions.pdp.decide(&request).await.is_permit()
    }

    /// The gold offer, or the agreement made of it, at `phase` for `peer`.
    async fn contract(&self, phase: PolicyPhase, peer: &str) -> Decision {
        let mut cx = EvalContextBuilder::new(chrono::Utc::now());
        if phase == PolicyPhase::ContractNegotiation {
            cx.peer(PeerContext {
                id: peer.to_string(),
                dataspace: None,
            });
        } else {
            cx.agreement(AgreementContext {
                id: "urn:agreement:1".into(),
                assigner: "did:web:provider".into(),
                assignee: peer.to_string(),
                signed_at: None,
                valid_until: None,
                active: true,
            });
        }
        self.extensions.credentials.fill(&mut cx).await;
        let request = DecisionRequest {
            phase,
            family: PolicyFamily::Contract,
            action: phase.action().to_string(),
            policies: vec![self.gold.clone()],
            context: cx.build(),
        };
        self.extensions.pdp.decide(&request).await
    }
}

/// A certified member sees and negotiates; a plain member only sees; a stranger does neither.
#[tokio::test]
async fn credentials_open_each_capability() {
    let scenario = Scenario::new().await;
    scenario.credentials.issue("did:web:member", &[MEMBER]);
    for (peer, sees, negotiates) in [
        (UNIVERSITY, true, true),
        ("did:web:member", true, false),
        (STRANGER, false, false),
    ] {
        assert_eq!(scenario.governed(Capability::Discover, peer).await, sees);
        let granted = scenario.governed(Capability::Negotiate, peer).await;
        assert_eq!(granted, negotiates, "{peer}");
    }
}

/// A participant named as an exception negotiates, and so sees, without any credential.
#[tokio::test]
async fn a_named_participant_needs_no_credentials() {
    let scenario = Scenario::new().await;
    assert!(scenario.governed(Capability::Negotiate, LAB).await);
    assert!(scenario.governed(Capability::Discover, LAB).await);
}

/// A credential that stops holding closes the next step.
#[tokio::test]
async fn an_expired_credential_stops_the_next_step() {
    let scenario = Scenario::new().await;
    assert!(scenario.governed(Capability::Negotiate, UNIVERSITY).await);
    scenario.credentials.issue(UNIVERSITY, &[MEMBER]);
    assert!(!scenario.governed(Capability::Negotiate, UNIVERSITY).await);
    assert!(scenario.governed(Capability::Discover, UNIVERSITY).await);
}

/// The offer is decided on the same credentials when negotiating, starting and reading.
#[tokio::test]
async fn the_offer_asks_for_the_credential_in_every_phase() {
    let scenario = Scenario::new().await;
    for phase in [
        PolicyPhase::ContractNegotiation,
        PolicyPhase::TransferStart,
        PolicyPhase::DataAccess,
    ] {
        let holder = scenario.contract(phase, UNIVERSITY).await;
        assert!(holder.is_permit(), "{phase:?}: {:?}", holder.reasons);
        assert!(!scenario.contract(phase, STRANGER).await.is_permit());
    }
}

/// While the source fails nobody holds anything: only the named participant goes on.
#[tokio::test]
async fn a_source_that_fails_denies_what_asks_for_credentials() {
    let scenario = Scenario::new().await;
    scenario.credentials.fail();
    assert!(!scenario.governed(Capability::Negotiate, UNIVERSITY).await);
    assert!(scenario.governed(Capability::Negotiate, LAB).await);
    let decision = scenario
        .contract(PolicyPhase::ContractNegotiation, UNIVERSITY)
        .await;
    assert!(!decision.is_permit());
    assert_eq!(decision.unknown, ["eunomia:credentialType"]);
}
