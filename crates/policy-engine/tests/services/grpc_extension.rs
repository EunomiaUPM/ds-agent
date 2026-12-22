//! gRPC policy extensions against a fake service in-process: Describe at boot, Measure while
//! evaluating, and what failures and the dataplane rule mean.

use std::net::SocketAddr;
use std::sync::Arc;

use chrono::Utc;
use common_access::facades::catalog::Capability;
use common_extensions::{
    ExtensionContext, ExtensionsConfig, FindingCode, GrpcExtensionConfig, Modality, Origin,
};
use policy_api::compiled::CompiledGovernance;
use policy_api::entities::{
    AgreementContext, Effect, EvalContextBuilder, PeerContext, PolicyFamily, PolicyPhase,
};
use policy_api::odrl::{OdrlConstraint, OdrlPolicy, PolicyKind};
use policy_api::services::decision::DecisionRequest;
use policy_api::setup::FrozenExtensions;
use policy_engine::remote::grpc::proto::measure_reply;
use policy_engine::remote::grpc::proto::policy_extension_server::{
    PolicyExtension, PolicyExtensionServer,
};
use policy_engine::remote::grpc::proto::typed_value;
use policy_engine::remote::grpc::proto::{
    ContextPart, DescribeReply, DescribeRequest, LeftOperandInfo, MeasureReply, MeasureRequest,
    TypedValue, ValueKind,
};
use policy_engine::remote::grpc::GrpcExtensions;
use policy_engine::PolicyEngine;
use tonic::{Request, Response, Status};

const HAS_PAID: &str = "https://billing.example/ns#hasPaid";

/// Says `did:web:payer` has paid, answers unknown for anyone else.
struct Billing {
    key: &'static str,
}

#[tonic::async_trait]
impl PolicyExtension for Billing {
    async fn describe(
        &self,
        _: Request<DescribeRequest>,
    ) -> Result<Response<DescribeReply>, Status> {
        Ok(Response::new(DescribeReply {
            version: "1.2.0".into(),
            operands: vec![LeftOperandInfo {
                key: self.key.into(),
                kind: i32::from(ValueKind::Bool),
                needs: vec![i32::from(ContextPart::Peer)],
                cache_ttl_ms: 0,
                description: "Whether the peer has paid".into(),
            }],
        }))
    }

    async fn measure(
        &self,
        request: Request<MeasureRequest>,
    ) -> Result<Response<MeasureReply>, Status> {
        let context: serde_json::Value = serde_json::from_str(&request.into_inner().context)
            .map_err(|e| Status::invalid_argument(e.to_string()))?;
        let result = match context["peer"]["id"].as_str() {
            Some("did:web:payer") => measure_reply::Result::Value(TypedValue {
                value: Some(typed_value::Value::Bool(true)),
            }),
            _ => measure_reply::Result::Unknown("no billing record".into()),
        };
        Ok(Response::new(MeasureReply {
            result: Some(result),
        }))
    }
}

async fn serve(key: &'static str) -> String {
    let addr: SocketAddr = {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        probe.local_addr().unwrap()
    };
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(PolicyExtensionServer::new(Billing { key }))
            .serve(addr),
    );
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    format!("http://{addr}")
}

fn service(endpoint: String, replaces: Vec<String>) -> GrpcExtensionConfig {
    GrpcExtensionConfig {
        name: "billing".into(),
        endpoint,
        timeout_ms: 500,
        replaces,
    }
}

async fn frozen(
    services: Vec<GrpcExtensionConfig>,
) -> ymir_core::errors::Outcome<FrozenExtensions> {
    let remote = GrpcExtensions::describe(&services).await?;
    let config = ExtensionsConfig {
        grpc: services,
        ..Default::default()
    };
    Ok(FrozenExtensions::freeze_remote(
        ExtensionContext::bare(),
        config,
        remote,
        |tables| Arc::new(PolicyEngine::new(tables)),
        |_| (),
    )?
    .0)
}

fn policy(kind: PolicyKind) -> OdrlPolicy {
    let mut policy = OdrlPolicy::new(kind);
    policy.id = Some("urn:policy:1".into());
    policy.target = Some("urn:dataset:1".into());
    policy.assigner = Some("did:web:p".into());
    policy
}

fn must_have_paid() -> OdrlPolicy {
    policy(PolicyKind::Set).permit(
        "eunomia:discover",
        vec![OdrlConstraint::atomic(HAS_PAID, "odrl:eq", true)],
    )
}

async fn discovers(frozen: &FrozenExtensions, peer: &str) -> bool {
    let governance = frozen
        .compiler
        .governance("urn:dataset:1", &must_have_paid())
        .unwrap();
    let mut cx = EvalContextBuilder::new(Utc::now());
    cx.peer(PeerContext {
        id: peer.into(),
        dataspace: None,
    });
    let request =
        CompiledGovernance::request(&[Arc::new(governance)], Capability::Discover, cx.build());
    frozen.pdp.decide(&request).await.is_permit()
}

/// A described operand joins the registry as a gRPC piece of the service's package.
#[tokio::test]
async fn described_operands_join_the_registry() {
    let frozen = frozen(vec![service(serve(HAS_PAID).await, vec![])])
        .await
        .unwrap();
    let entry = frozen
        .policy
        .left_operands
        .entry(HAS_PAID)
        .expect("registered");
    assert_eq!(entry.meta.modality, Modality::Grpc);
    assert_eq!(
        entry.meta.origin,
        Origin::Package {
            name: "billing".into(),
            version: "1.2.0".into()
        }
    );
}

/// The service's value decides; its unknown denies.
#[tokio::test]
async fn the_measured_value_decides_and_unknown_denies() {
    let frozen = frozen(vec![service(serve(HAS_PAID).await, vec![])])
        .await
        .unwrap();
    assert!(discovers(&frozen, "did:web:payer").await);
    assert!(!discovers(&frozen, "did:web:other").await);
}

/// A service that does not answer Describe stops the boot.
#[tokio::test]
async fn a_silent_service_stops_the_boot() {
    let refused = frozen(vec![service("http://127.0.0.1:9".into(), vec![])]).await;
    assert!(format!("{:?}", refused.err()).contains("EXT_GRPC_DESCRIBE"));
}

/// An offer and agreement may read a gRPC oracle PIP (`ex:hasPaid`), decided at `DataAccess`.
#[tokio::test]
async fn an_agreement_evaluates_a_remote_oracle_pip_at_data_access() {
    let frozen = frozen(vec![service(serve(HAS_PAID).await, vec![])])
        .await
        .unwrap();
    let agreement = policy(PolicyKind::Agreement).permit(
        "odrl:use",
        vec![OdrlConstraint::atomic(HAS_PAID, "odrl:eq", true)],
    );
    let compiled = Arc::new(frozen.compiler.compile(&agreement).expect("compiles"));
    assert!(compiled.per_access());

    // Round-trip through JSONB plan serialization before evaluating at DataAccess.
    let plan_json = serde_json::to_value(&*compiled).unwrap();
    let restored: Arc<policy_api::compiled::CompiledPolicy> =
        Arc::new(serde_json::from_value(plan_json).unwrap());

    let decide_for = |assignee: &str| {
        let mut cx = EvalContextBuilder::new(Utc::now());
        cx.agreement(AgreementContext {
            id: "urn:agreement:1".into(),
            assigner: "did:web:provider".into(),
            assignee: assignee.into(),
            signed_at: None,
            valid_until: None,
            active: true,
        });
        DecisionRequest {
            phase: PolicyPhase::DataAccess,
            family: PolicyFamily::Contract,
            action: PolicyPhase::DataAccess.action().to_string(),
            policies: vec![restored.clone()],
            context: cx.build(),
        }
    };
    let payer = frozen.pdp.decide(&decide_for("did:web:payer")).await;
    assert_eq!(payer.effect, Effect::Permit);
    let unpaid = frozen.pdp.decide(&decide_for("did:web:stranger")).await;
    assert_eq!(unpaid.effect, Effect::Deny);
}

/// Taking a core key needs `replaces`: without it the boot fails, with it it is a notice.
#[tokio::test]
async fn replacing_a_core_operand_must_be_explicit() {
    let endpoint = serve("odrl:dateTime").await;
    assert!(frozen(vec![service(endpoint.clone(), vec![])])
        .await
        .is_err());
    let frozen = frozen(vec![service(endpoint, vec!["odrl:dateTime".into()])])
        .await
        .unwrap();
    assert!(frozen
        .catalogue
        .findings
        .iter()
        .any(|f| f.code == FindingCode::CoreReplaced));
}
