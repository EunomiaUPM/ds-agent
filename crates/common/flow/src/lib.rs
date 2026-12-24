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

//! One skeleton for every controller: extract, check shape, load facts, check invariants,
//! apply, commit, respond.
//!
//! A [`FlowTrait`] holds only what varies per agent: how to load the facts a message needs and
//! how to apply it. The [`FlowRunner`] owns the order, so no controller can apply before
//! validating or validate against facts it did not load:
//!
//! ```text
//! adapter.extract → Input ─input rules─▶ ─message rules─▶ load → Facts ─guards─▶ ─fact rules─▶ ─policy─▶
//!   send (optional) ─reply rules─▶ begin unit of work → apply → commit → guards → adapter.respond
//! ```
//!
//! Rules come from the frozen checkpoints (`checkpoint!` and `#[rule]`, see [`checkpoint`]):
//!
//! ```rust,ignore
//! let runner = FlowRunner::from_checkpoints(flow, uow, &checkpoints)?
//!     .guard(Arc::new(IdempotencyGuard::new(store)))
//!     .policy(stage)
//!     .build();
//! let response = runner.serve(&adapter, MessageType::Request, request).await;
//! ```

// The tags name this crate as `::common_flow`, also from inside it.
extern crate self as common_flow;

mod adapter;
pub mod checkpoint;
mod ctx_ref;
mod error;
pub mod errors;
pub mod idempotency;
mod message;
mod ownership;
mod policy;
mod runner;

pub use adapter::FlowAdapterTrait;
pub use checkpoint::{
    BuiltRule, Checkpoint, CheckpointDecl, CheckpointExtensions, CheckpointRule, RuleDecl, RuleOn,
    CHECKPOINTS, RULES,
};
pub use ctx_ref::CtxRef;
pub use error::FlowError;
pub use idempotency::{
    ClaimOutcome, IdempotencyGuard, IdempotencyKey, IdempotencyRecord, IdempotencyStoreTrait,
    IdempotentFactsTrait, IdempotentOutputTrait, InMemoryIdempotencyStore,
    PostgresIdempotencyStore,
};
pub use message::DspMessage;
pub use ownership::{OwnedProcess, OwnedProcessTrait, Ownership};
pub use policy::PolicyStageTrait;
pub use runner::{FlowRunner, FlowRunnerBuilder};

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;
use ymir_core::errors::{Errors, Outcome};
use ymir_data::repo::sea_orm::UnitOfWork;

use common_validation::registry::RegistryKey;

/// Lazy cleanup or compensation callback awaited only when a flow run aborts or rolls back.
pub type RollbackFuture = Pin<Box<dyn Future<Output = Outcome<()>> + Send>>;

/// What a controller does for one agent and direction; the runner decides when.
#[async_trait::async_trait]
pub trait FlowTrait: Send + Sync + 'static {
    /// Closed set of messages or commands the flow handles; picks the rules.
    type Key: RegistryKey;
    /// Who acts: a verified peer over DSP, a user over RPC or management.
    type Caller: Send + Sync;
    /// What arrived, extracted but not checked against anything stored; kept to run it again.
    type Input: Clone + Send + Sync;
    /// The input plus everything loaded for it; what invariants are checked on.
    type Facts: Send + Sync;
    type Output: Send + Sync;

    /// Whether its messages come from a peer; only then a rule on [`DspMessage`] fits it.
    const HEARS_PEERS: bool = false;

    /// What the peer sent, for the rules that know nothing of this agent.
    fn heard(&self, _caller: &Self::Caller, _input: &Self::Input) -> Option<DspMessage> {
        None
    }

    fn key(&self, input: &Self::Input) -> Self::Key;

    /// Gathers the facts; the only I/O before the invariants are checked.
    async fn load(&self, cx: &FlowCx<'_, Self::Caller>, input: Self::Input)
        -> Outcome<Self::Facts>;

    /// Outbound call to a peer, made before `apply`; its answer is checked by the reply rules.
    async fn send(
        &self,
        _cx: &FlowCx<'_, Self::Caller>,
        _facts: &Self::Facts,
    ) -> Outcome<Option<Value>> {
        Ok(None)
    }

    /// Performs the change; every write goes through `cx.uow`.
    async fn apply(
        &self,
        cx: &FlowCx<'_, Self::Caller>,
        facts: Self::Facts,
        reply: Option<Value>,
    ) -> Outcome<Self::Output>;

    /// Whether `apply` failed because what `load` read has changed, so the flow runs again from
    /// there. Never for a flow that sends: the peer would get its message twice.
    fn is_stale(&self, _error: &Errors) -> bool {
        false
    }

    /// Optional compensation prepared after `load` and awaited if any later stage fails.
    fn on_rollback(
        &self,
        _caller: &Self::Caller,
        _key: &Self::Key,
        _facts: &Self::Facts,
    ) -> Option<RollbackFuture> {
        None
    }
}

/// What a flow sees while it runs: who acts and the unit of work its writes join.
pub struct FlowCx<'a, C> {
    pub caller: &'a C,
    pub uow: &'a UnitOfWork,
}

/// Optional checks around a flow (idempotency, peer authorization, policies).
#[async_trait::async_trait]
pub trait FlowGuardTrait<F: FlowTrait>: Send + Sync {
    /// Runs after `load`, before the fact rules; `Replay` answers without applying.
    async fn after_load(
        &self,
        _cx: &FlowCx<'_, F::Caller>,
        _key: &F::Key,
        _facts: &F::Facts,
    ) -> Result<GuardVerdict<F::Output>, FlowError> {
        Ok(GuardVerdict::Continue)
    }

    /// Runs once the change is committed; failures are logged, not returned.
    async fn after_commit(
        &self,
        _caller: &F::Caller,
        _key: &F::Key,
        _output: &F::Output,
    ) -> Outcome<()> {
        Ok(())
    }

    /// Optional cleanup prepared once `after_load` continues and awaited if any later stage fails.
    fn after_rollback(
        &self,
        _caller: &F::Caller,
        _key: &F::Key,
        _facts: &F::Facts,
    ) -> Option<RollbackFuture> {
        None
    }
}

/// A guard's answer: carry on, or answer now with an earlier output.
pub enum GuardVerdict<O> {
    Continue,
    Replay(O),
}

#[cfg(test)]
mod tests;
