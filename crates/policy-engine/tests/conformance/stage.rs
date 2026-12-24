//! The policy stage of a flow asks the credential source for whoever sent the message, with a
//! fake flow and a mocked store holding an offer that asks for a certificate.

use std::sync::Arc;

use common_extensions::{checkpoint, ExtensionContext, ExtensionsConfig};
use common_flow::{FlowCx, FlowTrait, PolicyStageTrait};
use policy_api::checkpoint::{PolicyStage, PolicySubjectTrait};
use policy_api::entities::{EvalContextBuilder, PeerContext, PolicyTarget, VerifiedCredential};
use policy_api::odrl::OdrlReader;
use policy_api::services::credentials::MockPeerCredentialsTrait;
use policy_api::services::store::MockPolicyStoreTrait;
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use serde_json::{json, Value};
use ymir_core::errors::Outcome;

const ISO: &str = "eunomia:Iso27001";
const HOLDER: &str = "did:web:university";

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Ask {
    Request,
}

/// A request over the offer, from `peer`.
#[derive(Clone)]
struct Request {
    peer: &'static str,
}

impl PolicySubjectTrait for Request {
    fn contract(&self) -> Option<PolicyTarget> {
        Some(PolicyTarget::Offer {
            offer: "urn:offer:gold".into(),
            dataset: "urn:dataset:consumption".into(),
        })
    }

    fn context(&self, cx: &mut EvalContextBuilder) {
        cx.peer(PeerContext {
            id: self.peer.to_string(),
            dataspace: None,
        });
    }
}

struct AskFlow;

#[async_trait::async_trait]
impl FlowTrait for AskFlow {
    type Key = Ask;
    type Caller = ();
    type Input = Request;
    type Facts = Request;
    type Output = ();

    fn key(&self, _: &Request) -> Ask {
        Ask::Request
    }

    async fn load(&self, _: &FlowCx<'_, ()>, input: Request) -> Outcome<Request> {
        Ok(input)
    }

    async fn apply(&self, _: &FlowCx<'_, ()>, _: Request, _: Option<Value>) -> Outcome<()> {
        Ok(())
    }
}

checkpoint!(
    "test.conformance.request",
    flow = AskFlow,
    key = Ask::Request,
    policy = ContractNegotiation
);

/// The stage, deciding the gold offer with a source that knows one holder of the certificate.
async fn stage() -> PolicyStage<AskFlow> {
    let mut source = MockPeerCredentialsTrait::new();
    source.expect_credentials().returning(|peer| {
        Ok(if peer == HOLDER {
            vec![VerifiedCredential::of_type(ISO)]
        } else {
            Vec::new()
        })
    });
    let extensions = FrozenExtensions::freeze(
        ExtensionContext::bare(),
        ExtensionsConfig::default(),
        |tables| Arc::new(PolicyEngine::new(tables)),
    )
    .expect("core pieces freeze")
    .with_credentials(Arc::new(source));
    let offer = json!({
        "@id": "urn:offer:gold", "@type": "Offer", "assigner": "did:web:provider",
        "target": "urn:dataset:consumption",
        "permission": [{"action": "use", "constraint": [
            {"leftOperand": "eunomia:credentialType", "operator": "eq", "rightOperand": ISO}
        ]}]
    });
    let offer = OdrlReader::read(&offer).await.expect("reads");
    let offer = Arc::new(extensions.compiler.compile(&offer).expect("compiles"));
    let mut store = MockPolicyStoreTrait::new();
    store
        .expect_policies()
        .returning(move |_| Ok(vec![offer.clone()]));
    PolicyStage::new(
        extensions.pdp.clone(),
        Arc::new(store),
        &extensions.checkpoints,
    )
    .expect("the checkpoint names a phase")
    .knowing_credentials(extensions.credentials.clone())
}

/// The holder's request goes on; the same request from a peer without the certificate is denied.
#[tokio::test]
async fn the_contract_is_decided_on_what_the_sender_holds() {
    let stage = stage().await;
    let holder = Request { peer: HOLDER };
    let stranger = Request {
        peer: "did:web:stranger",
    };

    assert!(stage.authorize(&(), &Ask::Request, &holder).await.is_ok());
    assert!(stage
        .authorize(&(), &Ask::Request, &stranger)
        .await
        .is_err());
}
