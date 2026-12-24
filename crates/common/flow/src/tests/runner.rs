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

//! FlowRunner stage order, with a fake flow that counts calls and stub guards.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use common_validation::{codes, violation, Stage, ValidationRegistry, Validator};
use ymir_core::errors::Errors;
use ymir_data::repo::sea_orm::{AutocommitUnitOfWorkFactory, UnitOfWorkFactoryTrait};

use super::WithRule;
use crate::errors::ConflictErrors;
use crate::*;

#[derive(Default)]
struct CountingFlow {
    loads: AtomicUsize,
    sends: AtomicUsize,
    applies: AtomicUsize,
    send_reply: Option<Value>,
}

#[async_trait::async_trait]
impl FlowTrait for CountingFlow {
    type Key = ();
    type Caller = ();
    type Input = u32;
    type Facts = u32;
    type Output = u32;

    fn key(&self, _: &u32) {}

    async fn load(&self, _: &FlowCx<'_, ()>, input: u32) -> Outcome<u32> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        Ok(input * 10)
    }

    async fn send(&self, _: &FlowCx<'_, ()>, _: &u32) -> Outcome<Option<Value>> {
        self.sends.fetch_add(1, Ordering::SeqCst);
        Ok(self.send_reply.clone())
    }

    async fn apply(&self, cx: &FlowCx<'_, ()>, facts: u32, _: Option<Value>) -> Outcome<u32> {
        self.applies.fetch_add(1, Ordering::SeqCst);
        cx.uow.on_commit(|| {});
        Ok(facts + 1)
    }
}

impl CountingFlow {
    fn counts(&self) -> (usize, usize, usize) {
        (
            self.loads.load(Ordering::SeqCst),
            self.sends.load(Ordering::SeqCst),
            self.applies.load(Ordering::SeqCst),
        )
    }
}

fn rules(pass_when: fn(&u32) -> bool) -> Arc<ValidationRegistry<(), u32>> {
    Arc::new(ValidationRegistry::new("test").with(
        (),
        Stage::Shape,
        Validator::new().rule(move |n: &u32| {
            if pass_when(n) {
                Ok(())
            } else {
                Err(violation("n", codes::NOT_ALLOWED, "rejected"))
            }
        }),
    ))
}

fn runner(
    flow: Arc<CountingFlow>,
    input_ok: fn(&u32) -> bool,
    facts_ok: fn(&u32) -> bool,
) -> FlowRunnerBuilder<CountingFlow> {
    FlowRunner::builder(
        flow,
        Arc::new(AutocommitUnitOfWorkFactory),
        rules(input_ok),
        rules(facts_ok),
    )
}

/// A clean run loads, sends, applies and returns the output.
#[tokio::test]
async fn clean_run_goes_through_every_stage() {
    let flow = Arc::new(CountingFlow::default());
    let out = runner(flow.clone(), |_| true, |_| true)
        .build()
        .run(&(), 4)
        .await
        .unwrap();
    assert_eq!(out, 41);
    assert_eq!(flow.counts(), (1, 1, 1));
}

/// Input rule failures stop the run before any load or write.
#[tokio::test]
async fn input_rules_stop_before_load() {
    let flow = Arc::new(CountingFlow::default());
    let err = runner(flow.clone(), |_| false, |_| true)
        .build()
        .run(&(), 4)
        .await
        .unwrap_err();
    assert!(matches!(err, FlowError::Rejected(_)));
    assert_eq!(flow.counts(), (0, 0, 0));
}

/// Fact rule failures stop the run after load and before send or apply.
#[tokio::test]
async fn fact_rules_stop_before_apply() {
    let flow = Arc::new(CountingFlow::default());
    let err = runner(flow.clone(), |_| true, |n| *n < 10)
        .build()
        .run(&(), 4)
        .await
        .unwrap_err();
    assert_eq!(err.status(), 400);
    assert_eq!(flow.counts(), (1, 0, 0));
}

/// A stale-version violation is reported as a conflict.
#[tokio::test]
async fn stale_violations_become_conflicts() {
    let flow = Arc::new(CountingFlow::default());
    let facts = Arc::new(ValidationRegistry::new("t").with(
        (),
        Stage::Integrity,
        Validator::new().rule(|_: &u32| Err(violation("version", codes::STALE, "changed"))),
    ));
    let err = FlowRunner::builder(
        flow,
        Arc::new(AutocommitUnitOfWorkFactory),
        rules(|_| true),
        facts,
    )
    .build()
    .run(&(), 1)
    .await
    .unwrap_err();
    assert_eq!(err.status(), 409);
}

/// A reply that breaks the reply rules is rejected and nothing is applied.
#[tokio::test]
async fn reply_rules_stop_before_apply() {
    let flow = Arc::new(CountingFlow {
        send_reply: Some(serde_json::json!({"ok": false})),
        ..Default::default()
    });
    let reply_rules = Arc::new(ValidationRegistry::new("reply").with(
        (),
        Stage::Shape,
        Validator::new().ensure("ok", "peer refused", |v: &Value| v["ok"] == true),
    ));
    let err = runner(flow.clone(), |_| true, |_| true)
        .reply_rules(reply_rules)
        .build()
        .run(&(), 1)
        .await
        .unwrap_err();
    assert!(matches!(err, FlowError::Rejected(_)));
    assert_eq!(flow.counts(), (1, 1, 0));
}

struct ReplayGuard;

#[async_trait::async_trait]
impl FlowGuardTrait<CountingFlow> for ReplayGuard {
    async fn after_load(
        &self,
        _: &FlowCx<'_, ()>,
        _: &(),
        facts: &u32,
    ) -> Result<GuardVerdict<u32>, FlowError> {
        Ok(GuardVerdict::Replay(*facts))
    }
}

/// A guard replay answers with the earlier output and skips the rules and apply.
#[tokio::test]
async fn guard_replay_skips_rules_and_apply() {
    let flow = Arc::new(CountingFlow::default());
    let out = runner(flow.clone(), |_| true, |_| false)
        .guard(Arc::new(ReplayGuard))
        .build()
        .run(&(), 3)
        .await
        .unwrap();
    assert_eq!(out, 30);
    assert_eq!(flow.counts(), (1, 0, 0));
}

#[derive(Default)]
struct RecordingGuard {
    seen: AtomicUsize,
}

#[async_trait::async_trait]
impl FlowGuardTrait<CountingFlow> for RecordingGuard {
    async fn after_commit(&self, _: &(), _: &(), output: &u32) -> Outcome<()> {
        self.seen.store(*output as usize, Ordering::SeqCst);
        Ok(())
    }
}

/// Guards see the output only after a successful commit.
#[tokio::test]
async fn guards_see_the_committed_output() {
    let guard = Arc::new(RecordingGuard::default());
    let ok = runner(Arc::new(CountingFlow::default()), |_| true, |_| true)
        .guard(guard.clone())
        .build();
    ok.run(&(), 2).await.unwrap();
    assert_eq!(guard.seen.load(Ordering::SeqCst), 21);

    let failing = Arc::new(RecordingGuard::default());
    let rejected = runner(Arc::new(CountingFlow::default()), |_| true, |_| false)
        .guard(failing.clone())
        .build();
    assert!(rejected.run(&(), 2).await.is_err());
    assert_eq!(failing.seen.load(Ordering::SeqCst), 0);
}

/// Commit hooks run on commit and are dropped on rollback.
#[tokio::test]
async fn commit_hooks_only_run_on_commit() {
    let hits = Arc::new(AtomicUsize::new(0));
    let committed = UnitOfWork::autocommit();
    let h = hits.clone();
    committed.on_commit(move || {
        h.fetch_add(1, Ordering::SeqCst);
    });
    committed.commit().await.unwrap();

    let rolled_back = UnitOfWork::autocommit();
    let h = hits.clone();
    rolled_back.on_commit(move || {
        h.fetch_add(1, Ordering::SeqCst);
    });
    rolled_back.rollback().await.unwrap();
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

/// Missing resources map to 404, conflicts to 409, and parse errors to 400; anything else is a 500.
#[test]
fn ymir_errors_map_to_flow_errors() {
    let missing: FlowError =
        ymir_core::errors::Errors::missing_resource("x", "process not found").into();
    assert_eq!(missing.status(), 404);
    let conflict: FlowError = ymir_core::errors::Errors::conflict("stale version").into();
    assert_eq!(conflict.status(), 409);
    let parse: FlowError = ymir_core::errors::Errors::parse("bad").into();
    assert_eq!(parse.status(), 400);
    let db: FlowError = ymir_core::errors::Errors::db("down").into();
    assert_eq!(db.status(), 500);
    assert_eq!(db.reasons(), vec!["internal error"]);
}

struct CountingUowFactory {
    begins: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl UnitOfWorkFactoryTrait for CountingUowFactory {
    async fn begin(&self) -> Outcome<UnitOfWork> {
        self.begins.fetch_add(1, Ordering::SeqCst);
        Ok(UnitOfWork::autocommit())
    }
}

struct OrderCheckingFlow {
    uow_begins: Arc<AtomicUsize>,
    fail_send: bool,
}

#[async_trait::async_trait]
impl FlowTrait for OrderCheckingFlow {
    type Key = ();
    type Caller = ();
    type Input = u32;
    type Facts = u32;
    type Output = u32;

    fn key(&self, _: &u32) {}

    async fn load(&self, cx: &FlowCx<'_, ()>, input: u32) -> Outcome<u32> {
        assert_eq!(self.uow_begins.load(Ordering::SeqCst), 0);
        assert!(cx.uow.executor().is_none());
        Ok(input)
    }

    async fn send(&self, cx: &FlowCx<'_, ()>, _: &u32) -> Outcome<Option<Value>> {
        assert_eq!(self.uow_begins.load(Ordering::SeqCst), 0);
        assert!(cx.uow.executor().is_none());
        if self.fail_send {
            return Err(ymir_core::errors::Errors::crazy("peer timeout"));
        }
        Ok(None)
    }

    async fn apply(&self, _: &FlowCx<'_, ()>, facts: u32, _: Option<Value>) -> Outcome<u32> {
        assert_eq!(self.uow_begins.load(Ordering::SeqCst), 1);
        Ok(facts + 1)
    }
}

/// The unit of work opens strictly around `apply`, never during `load` or `send`.
#[tokio::test]
async fn unit_of_work_opens_only_for_apply_after_send() {
    let begins = Arc::new(AtomicUsize::new(0));
    let uow = Arc::new(CountingUowFactory {
        begins: begins.clone(),
    });
    let ok_flow = Arc::new(OrderCheckingFlow {
        uow_begins: begins.clone(),
        fail_send: false,
    });
    let ok_runner =
        FlowRunner::builder(ok_flow, uow.clone(), rules(|_| true), rules(|_| true)).build();
    assert_eq!(ok_runner.run(&(), 10).await.unwrap(), 11);
    assert_eq!(begins.load(Ordering::SeqCst), 1);

    begins.store(0, Ordering::SeqCst);
    let failing_flow = Arc::new(OrderCheckingFlow {
        uow_begins: begins.clone(),
        fail_send: true,
    });
    let fail_runner =
        FlowRunner::builder(failing_flow, uow, rules(|_| true), rules(|_| true)).build();
    assert!(fail_runner.run(&(), 10).await.is_err());
    assert_eq!(begins.load(Ordering::SeqCst), 0);
}

/// A peer's refusal is reported as a 502 that carries what the peer answered.
#[test]
fn peer_failures_map_to_bad_gateway() {
    let refused = ymir_core::errors::Errors::petition(
        "http://peer/transfers/request",
        "POST",
        ymir_core::errors::PetitionFailure::HttpStatus(axum::http::StatusCode::BAD_REQUEST),
        "code: is required",
    )
    .with_http_code(axum::http::StatusCode::BAD_REQUEST);
    let err: FlowError = refused.into();
    assert_eq!(err.status(), 502);
    assert_eq!(err.reasons(), vec!["peer answered 400: code: is required"]);
}

/// Fails its first `stale` applies as if someone had moved the process after `load`.
struct MovingFlow {
    stale: usize,
    loads: AtomicUsize,
}

impl MovingFlow {
    fn new(stale: usize) -> Arc<Self> {
        Arc::new(Self {
            stale,
            loads: AtomicUsize::new(0),
        })
    }
}

#[async_trait::async_trait]
impl FlowTrait for MovingFlow {
    type Key = ();
    type Caller = ();
    type Input = u32;
    type Facts = usize;
    type Output = usize;

    fn key(&self, _: &u32) {}

    async fn load(&self, _: &FlowCx<'_, ()>, _: u32) -> Outcome<usize> {
        Ok(self.loads.fetch_add(1, Ordering::SeqCst) + 1)
    }

    async fn apply(&self, _: &FlowCx<'_, ()>, load: usize, _: Option<Value>) -> Outcome<usize> {
        if load <= self.stale {
            return Err(Errors::conflict("changed meanwhile"));
        }
        Ok(load)
    }

    fn is_stale(&self, error: &Errors) -> bool {
        error.is_conflict()
    }
}

fn moving(flow: Arc<MovingFlow>) -> FlowRunner<MovingFlow> {
    let facts = Arc::new(ValidationRegistry::new("t").with((), Stage::Shape, Validator::new()));
    FlowRunner::builder(
        flow,
        Arc::new(AutocommitUnitOfWorkFactory),
        rules(|_| true),
        facts,
    )
    .build()
}

/// Facts that changed before the write are loaded again, and the message still applies.
#[tokio::test]
async fn a_stale_apply_runs_again_from_load() {
    let flow = MovingFlow::new(1);
    assert_eq!(moving(flow.clone()).run(&(), 1).await.unwrap(), 2);
    assert_eq!(flow.loads.load(Ordering::SeqCst), 2);
}

/// Facts that never settle end in a 409 after three passes.
#[tokio::test]
async fn facts_that_keep_changing_are_a_conflict() {
    let flow = MovingFlow::new(usize::MAX);
    let err = moving(flow.clone()).run(&(), 1).await.unwrap_err();
    assert_eq!(err.status(), 409);
    assert_eq!(flow.loads.load(Ordering::SeqCst), 3);
}
