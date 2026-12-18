//! A few tagged pieces so the tests freeze real tables, as the engine's core would.

use std::sync::Arc;

use chrono::{DateTime, TimeDelta, Utc};
use common::extensions::{ExtensionContext, ExtensionsConfig, Freezer};
use policy_api::compiled::PolicyCompiler;
use policy_api::entities::Vocabulary;
use policy_api::entities::{EvalContext, Truth, Value};
use policy_api::extensions::{ActionTrait, LeftOperandTrait, OperatorTrait, PolicyExtensions};
use policy_api::services::vocabulary::service::CoreVocabulary;
use policy_api::{action, left_operand, operator};
use ymir_core::errors::Outcome;

#[derive(Default)]
pub struct Use;

#[action("odrl:use")]
impl ActionTrait for Use {}

#[derive(Default)]
pub struct Read;

#[action("odrl:read", included_in = "odrl:use")]
impl ActionTrait for Read {}

#[derive(Default)]
pub struct Discover;

#[action(
    "eunomia:discover",
    included_in = "eunomia:negotiate",
    family = "governance"
)]
impl ActionTrait for Discover {}

#[derive(Default)]
pub struct Negotiate;

#[action("eunomia:negotiate", family = "governance")]
impl ActionTrait for Negotiate {}

#[derive(Default)]
pub struct Now;

#[left_operand("odrl:dateTime", needs = [Clock])]
impl LeftOperandTrait for Now {
    type Value = DateTime<Utc>;

    async fn value(&self, cx: &EvalContext) -> Outcome<DateTime<Utc>> {
        Ok(cx.now())
    }
}

#[derive(Default)]
pub struct Elapsed;

#[left_operand("eunomia:sinceAgreement", needs = [Clock, Agreement])]
impl LeftOperandTrait for Elapsed {
    type Value = TimeDelta;

    async fn value(&self, cx: &EvalContext) -> Outcome<TimeDelta> {
        Ok(cx.now() - cx.now())
    }
}

/// Uses so far, as the dataplane counts them.
#[derive(Default)]
pub struct Count;

#[left_operand("odrl:count", needs = [Usage])]
impl LeftOperandTrait for Count {
    type Value = u64;

    async fn value(&self, cx: &EvalContext) -> Outcome<u64> {
        Ok(cx.usage()?.count)
    }
}

/// Measured only where the offer is known, which no `use` phase after negotiation has.
#[derive(Default)]
pub struct OfferOnly;

#[left_operand("eunomia:offerOnly", kind = Text, needs = [Usage, Offer])]
impl LeftOperandTrait for OfferOnly {
    async fn value(&self, _cx: &EvalContext) -> Outcome<Value> {
        Ok(Value::Text(String::new()))
    }
}

/// The peer's verified credential types, a set as the core piece measures them.
#[derive(Default)]
pub struct CredentialType;

#[left_operand("eunomia:credentialType", kind = Concept, needs = [Credentials])]
impl LeftOperandTrait for CredentialType {
    async fn value(&self, cx: &EvalContext) -> Outcome<Value> {
        let held = cx.credential_types()?.into_iter().map(Value::Concept);
        Ok(Value::List(held.collect()))
    }

    fn measures_set(&self) -> bool {
        true
    }
}

/// The data space of the request, which no checkpoint fills yet.
#[derive(Default)]
pub struct Dataspace;

#[left_operand("eunomia:dataspace", kind = Concept, needs = [Dataspace])]
impl LeftOperandTrait for Dataspace {
    async fn value(&self, _cx: &EvalContext) -> Outcome<Value> {
        Ok(Value::Concept(String::new()))
    }
}

#[derive(Default)]
pub struct Eq;

#[operator("odrl:eq", accepts = [Number, Text, Concept])]
impl OperatorTrait for Eq {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(Some(left == right))
    }
}

#[derive(Default)]
pub struct Lt;

#[operator("odrl:lt", accepts = Ordered)]
impl OperatorTrait for Lt {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(left.compare(right).map(|o| o.is_lt()))
    }
}

#[derive(Default)]
pub struct Lteq;

#[operator("odrl:lteq", accepts = Ordered)]
impl OperatorTrait for Lteq {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(left.compare(right).map(|o| o.is_le()))
    }
}

#[derive(Default)]
pub struct Gt;

#[operator("odrl:gt", accepts = Ordered)]
impl OperatorTrait for Gt {
    fn compare(&self, left: &Value, right: &Value) -> Truth {
        Truth::from(left.compare(right).map(|o| o.is_gt()))
    }
}

#[derive(Default)]
pub struct IsAnyOf;

#[operator("odrl:isAnyOf", accepts = [Number, Text, Concept])]
impl OperatorTrait for IsAnyOf {
    fn compare(&self, _left: &Value, _right: &Value) -> Truth {
        Truth::Unknown
    }
}

pub struct TestPieces;

impl TestPieces {
    pub fn extensions() -> Arc<PolicyExtensions> {
        let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
        let frozen = PolicyExtensions::freeze(&mut freezer);
        freezer.finish().expect("test pieces freeze");
        Arc::new(frozen)
    }

    pub fn compiler() -> PolicyCompiler {
        PolicyCompiler::new(
            Self::extensions(),
            Arc::new(CoreVocabulary::new(Vocabulary::open())),
        )
    }
}
