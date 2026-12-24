/*
 * Copyright (C) 2026 - Universidad Politécnica de Madrid - UPM
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program. If not, see <https://www.gnu.org/licenses/>.
 */

//! Checkpoints and tagged rules: freezing the linked lists, the runner built from them, the
//! ownership rule and the policy stage, with a fake flow whose facts say who owns them.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common_dsp::DspActor;
use common_extensions::{
    checkpoint, rules, ExtensionContext, ExtensionsConfig, FindingCode, Freezer,
};
use common_validation::{codes, violation, Stage, Validator, Violations};
use serde_json::Value;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_data::repo::sea_orm::AutocommitUnitOfWorkFactory;
use ymir_oauth::Owner;

use crate::*;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Msg {
    Open,
    Move,
    Orphan,
}

#[derive(Clone)]
struct Input {
    msg: Msg,
    n: u32,
    peer: &'static str,
}

struct Facts {
    n: u32,
    actor: DspActor,
    owner: Owner,
    counterparty: Option<&'static str>,
}

impl OwnedProcessTrait for Facts {
    fn ownership(&self) -> Option<OwnedProcess<'_>> {
        self.counterparty.map(|counterparty| OwnedProcess {
            actor: &self.actor,
            owner: self.owner.clone(),
            counterparty,
        })
    }
}

#[derive(Default)]
struct TaggedFlow {
    sends: AtomicUsize,
}

#[async_trait::async_trait]
impl FlowTrait for TaggedFlow {
    type Key = Msg;
    type Caller = ();
    type Input = Input;
    type Facts = Facts;
    type Output = u32;

    fn key(&self, input: &Input) -> Msg {
        input.msg.clone()
    }

    async fn load(&self, _: &FlowCx<'_, ()>, input: Input) -> Outcome<Facts> {
        let counterparty = (input.msg == Msg::Move).then_some("did:web:owner");
        Ok(Facts {
            n: input.n,
            actor: DspActor::Peer {
                participant_id: input.peer.to_string(),
            },
            owner: Owner::private(&UserInfo::system()),
            counterparty,
        })
    }

    async fn send(&self, _: &FlowCx<'_, ()>, _: &Facts) -> Outcome<Option<Value>> {
        self.sends.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    }

    async fn apply(&self, _: &FlowCx<'_, ()>, facts: Facts, _: Option<Value>) -> Outcome<u32> {
        Ok(facts.n)
    }
}

checkpoint!(
    "test.tagged.open",
    flow = TaggedFlow,
    key = Msg::Open,
    policy = TransferStart
);
checkpoint!(
    "test.tagged.move",
    flow = TaggedFlow,
    key = Msg::Move,
    owned
);

struct TaggedRules;

#[rules]
impl TaggedRules {
    /// Inputs above 100 are malformed, on every checkpoint of the flow.
    #[rule("test.tagged.*", stage = Shape)]
    fn small() -> Validator<Input> {
        Validator::new().rule(|i: &Input| {
            if i.n <= 100 {
                Ok(())
            } else {
                Err(violation("n", codes::MALFORMED, "too big"))
            }
        })
    }

    /// Opening needs an even number.
    #[rule("test.tagged.open", stage = Domain)]
    fn even() -> Validator<Facts> {
        Validator::new().ensure("n", "odd", |f: &Facts| f.n.is_multiple_of(2))
    }
}

/// Counts calls and denies odd numbers.
#[derive(Default)]
struct OddDenied {
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl PolicyStageTrait<TaggedFlow> for OddDenied {
    async fn authorize(&self, _: &(), _: &Msg, facts: &Facts) -> Result<(), Violations> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if facts.n.is_multiple_of(2) {
            Ok(())
        } else {
            Err(violation(
                "policy",
                common_validation::ViolationCode(2000),
                "odd",
            ))
        }
    }
}

/// Answers every message from an earlier run.
struct AlwaysReplay;

#[async_trait::async_trait]
impl FlowGuardTrait<TaggedFlow> for AlwaysReplay {
    async fn after_load(
        &self,
        _: &FlowCx<'_, ()>,
        _: &Msg,
        _: &Facts,
    ) -> Result<GuardVerdict<u32>, FlowError> {
        Ok(GuardVerdict::Replay(7))
    }
}

fn frozen() -> CheckpointExtensions {
    let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
    let frozen = CheckpointExtensions::freeze(&mut freezer);
    freezer.finish().unwrap();
    frozen
}

fn runner(flow: Arc<TaggedFlow>) -> FlowRunnerBuilder<TaggedFlow> {
    FlowRunner::from_checkpoints(flow, Arc::new(AutocommitUnitOfWorkFactory), &frozen()).unwrap()
}

fn input(msg: Msg, n: u32, peer: &'static str) -> Input {
    Input { msg, n, peer }
}

/// Tagged checkpoints and rules from this crate reach the linked lists and freeze cleanly.
#[test]
fn linked_checkpoints_and_rules_freeze() {
    let frozen = frozen();
    let open = frozen.checkpoints.get("test.tagged.open").unwrap();
    assert_eq!(open.policy, Some("TransferStart"));
    assert!(frozen.rules.get("test.tagged.*#small").is_some());
    assert!(frozen.rules.get("test.tagged.move#owned").is_some());
    assert_eq!(frozen.rules_of("test.tagged.open").count(), 2);
}

/// The runner built from checkpoints runs each stage's tagged rules.
#[tokio::test]
async fn runner_runs_the_tagged_rules() {
    let runner = runner(Arc::new(TaggedFlow::default())).build();
    assert_eq!(runner.run(&(), input(Msg::Open, 4, "x")).await.unwrap(), 4);
    let shape = runner
        .run(&(), input(Msg::Open, 400, "x"))
        .await
        .unwrap_err();
    assert!(matches!(shape, FlowError::Rejected(_)));
    let domain = runner.run(&(), input(Msg::Open, 3, "x")).await.unwrap_err();
    assert_eq!(domain.status(), 400);
}

/// A key no checkpoint names is rejected, as with a hand-built registry.
#[tokio::test]
async fn key_without_checkpoint_is_rejected() {
    let runner = runner(Arc::new(TaggedFlow::default())).build();
    let err = runner
        .run(&(), input(Msg::Orphan, 2, "x"))
        .await
        .unwrap_err();
    assert_eq!(err.status(), 400);
}

/// Someone else's process answers like a missing one.
#[tokio::test]
async fn owned_checkpoint_hides_other_peers_processes() {
    let runner = runner(Arc::new(TaggedFlow::default())).build();
    let err = runner
        .run(&(), input(Msg::Move, 2, "did:web:intruder"))
        .await
        .unwrap_err();
    assert!(matches!(err, FlowError::NotFound(_)));
    let ok = runner.run(&(), input(Msg::Move, 2, "did:web:owner")).await;
    assert_eq!(ok.unwrap(), 2);
}

/// A denial of the policy stage is a 403 and nothing is sent.
#[tokio::test]
async fn policy_denial_stops_before_send() {
    let flow = Arc::new(TaggedFlow::default());
    let stage = Arc::new(OddDenied::default());
    let runner = runner(flow.clone()).policy(stage.clone()).build();
    let err = runner
        .run(&(), input(Msg::Move, 3, "did:web:owner"))
        .await
        .unwrap_err();
    assert!(matches!(err, FlowError::Denied(_)));
    assert_eq!(err.status(), 403);
    assert_eq!(flow.sends.load(Ordering::SeqCst), 0);
    assert_eq!(stage.calls.load(Ordering::SeqCst), 1);
}

/// A replayed message is answered before the policy stage, which never sees it.
#[tokio::test]
async fn replay_is_not_reevaluated() {
    let stage = Arc::new(OddDenied::default());
    let runner = runner(Arc::new(TaggedFlow::default()))
        .guard(Arc::new(AlwaysReplay))
        .policy(stage.clone())
        .build();
    assert_eq!(
        runner
            .run(&(), input(Msg::Move, 3, "did:web:owner"))
            .await
            .unwrap(),
        7
    );
    assert_eq!(stage.calls.load(Ordering::SeqCst), 0);
}

fn decl(checkpoint: &'static str, on: RuleOn) -> RuleDecl {
    RuleDecl {
        checkpoint,
        name: "r",
        stage: Stage::Domain,
        on,
        crate_name: "common-flow",
        crate_version: "0",
        replaces: false,
        description: "",
        subject: "Validator<Facts>",
        build: || Arc::new(Validator::<Facts>::new()) as BuiltRule,
    }
}

/// A rule whose validator does not fit its stage stops the boot.
#[test]
fn rule_with_wrong_subject_is_a_finding() {
    let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
    let _ = CheckpointExtensions::freeze_from(
        &mut freezer,
        CHECKPOINTS.iter(),
        [decl("test.tagged.open", RuleOn::Input)].iter(),
    );
    let findings = freezer.finish().unwrap_err();
    assert_eq!(findings[0].code, FindingCode::RuleSubject);
}

/// A rule on a checkpoint nobody declares stops the boot.
#[test]
fn rule_on_unknown_checkpoint_is_a_finding() {
    let mut freezer = Freezer::new(ExtensionContext::bare(), ExtensionsConfig::default());
    let _ = CheckpointExtensions::freeze_from(
        &mut freezer,
        CHECKPOINTS.iter(),
        [decl("test.nowhere", RuleOn::Facts)].iter(),
    );
    let findings = freezer.finish().unwrap_err();
    assert_eq!(findings[0].code, FindingCode::UnknownCheckpoint);
}
