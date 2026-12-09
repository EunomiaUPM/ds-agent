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

//! Runs a flow in the fixed order; every controller goes through here.

use std::sync::Arc;

use serde_json::Value;

use crate::flow::{
    FlowAdapterTrait, FlowCx, FlowError, FlowGuardTrait, FlowTrait, GuardVerdict, RollbackFuture,
    UnitOfWork, UnitOfWorkFactoryTrait,
};
use crate::validation::ValidationRegistry;

/// A flow with its rules, unit of work factory and guards.
pub struct FlowRunner<F: FlowTrait> {
    flow: Arc<F>,
    input_rules: Arc<ValidationRegistry<F::Key, F::Input>>,
    fact_rules: Arc<ValidationRegistry<F::Key, F::Facts>>,
    reply_rules: Option<Arc<ValidationRegistry<F::Key, Value>>>,
    uow: Arc<dyn UnitOfWorkFactoryTrait>,
    guards: Vec<Arc<dyn FlowGuardTrait<F>>>,
}

/// Builder of a [`FlowRunner`]; both rule registries are required so no stage is skipped.
pub struct FlowRunnerBuilder<F: FlowTrait> {
    runner: FlowRunner<F>,
}

impl<F: FlowTrait> FlowRunnerBuilder<F> {
    /// Rules for the peer's answer to `send`.
    pub fn reply_rules(mut self, rules: Arc<ValidationRegistry<F::Key, Value>>) -> Self {
        self.runner.reply_rules = Some(rules);
        self
    }

    /// Adds a guard; guards run in the order they are added.
    pub fn guard(mut self, guard: Arc<dyn FlowGuardTrait<F>>) -> Self {
        self.runner.guards.push(guard);
        self
    }

    pub fn build(self) -> FlowRunner<F> {
        self.runner
    }
}

impl<F: FlowTrait> FlowRunner<F> {
    pub fn builder(
        flow: Arc<F>,
        uow: Arc<dyn UnitOfWorkFactoryTrait>,
        input_rules: Arc<ValidationRegistry<F::Key, F::Input>>,
        fact_rules: Arc<ValidationRegistry<F::Key, F::Facts>>,
    ) -> FlowRunnerBuilder<F> {
        FlowRunnerBuilder {
            runner: FlowRunner {
                flow,
                input_rules,
                fact_rules,
                reply_rules: None,
                uow,
                guards: Vec::new(),
            },
        }
    }

    pub fn input_rules(&self) -> &Arc<ValidationRegistry<F::Key, F::Input>> {
        &self.input_rules
    }

    pub fn fact_rules(&self) -> &Arc<ValidationRegistry<F::Key, F::Facts>> {
        &self.fact_rules
    }

    /// Extract with `adapter`, run, and answer with the output or the error.
    pub async fn serve<A: FlowAdapterTrait<F>>(
        &self,
        adapter: &A,
        key: F::Key,
        raw: A::Raw,
    ) -> A::Response {
        let (context, result) = match adapter.extract(&key, raw).await {
            Ok((caller, input)) => (
                adapter.error_context(&input),
                self.run(&caller, input).await,
            ),
            Err(err) => (A::ErrorContext::default(), Err(err)),
        };
        match result {
            Ok(output) => adapter.respond(&key, output),
            Err(err) => {
                Self::log(&key, &err);
                adapter.reject(&key, context, err)
            }
        }
    }

    /// Runs `load` and `send` outside any SQL transaction, opening `uow.begin()` strictly around `apply`.
    #[tracing::instrument(level = "info", skip_all, err(Display), fields(key = ?self.flow.key(&input)))]
    pub async fn run(&self, caller: &F::Caller, input: F::Input) -> Result<F::Output, FlowError> {
        let key = self.flow.key(&input);
        self.input_rules
            .validate(&key, &input)
            .map_err(FlowError::from_violations)?;

        let read_uow = UnitOfWork::autocommit();
        let read_cx = FlowCx {
            caller,
            uow: &read_uow,
        };
        let facts = self.flow.load(&read_cx, input).await?;

        let mut rollback_hooks: Vec<RollbackFuture> = Vec::new();
        if let Some(hook) = self.flow.on_rollback(caller, &key, &facts) {
            rollback_hooks.push(hook);
        }

        for guard in &self.guards {
            match guard.after_load(&read_cx, &key, &facts).await {
                Ok(GuardVerdict::Continue) => {
                    if let Some(hook) = guard.after_rollback(caller, &key, &facts) {
                        rollback_hooks.push(hook);
                    }
                }
                Ok(GuardVerdict::Replay(output)) => return Ok(output),
                Err(err) => {
                    Self::run_rollbacks(rollback_hooks).await;
                    return Err(err);
                }
            }
        }

        if let Err(violations) = self.fact_rules.validate(&key, &facts) {
            Self::run_rollbacks(rollback_hooks).await;
            return Err(FlowError::from_violations(violations));
        }

        let reply_from_peer = match self.flow.send(&read_cx, &facts).await {
            Ok(reply) => reply,
            Err(err) => {
                Self::run_rollbacks(rollback_hooks).await;
                return Err(err.into());
            }
        };

        if let (Some(reply), Some(rules)) = (&reply_from_peer, &self.reply_rules) {
            if let Err(violations) = rules.validate(&key, reply) {
                Self::run_rollbacks(rollback_hooks).await;
                return Err(FlowError::from_violations(violations));
            }
        }

        let uow = match self.uow.begin().await {
            Ok(uow) => uow,
            Err(err) => {
                Self::run_rollbacks(rollback_hooks).await;
                return Err(err.into());
            }
        };

        let applied = {
            let tx_cx = FlowCx { caller, uow: &uow };
            self.flow.apply(&tx_cx, facts, reply_from_peer).await
        };

        let output = match applied {
            Ok(output) => output,
            Err(err) => {
                let _ = uow.rollback().await;
                Self::run_rollbacks(rollback_hooks).await;
                return Err(err.into());
            }
        };

        if let Err(err) = uow.commit().await {
            Self::run_rollbacks(rollback_hooks).await;
            return Err(err.into());
        }
        drop(rollback_hooks);

        for guard in &self.guards {
            if let Err(err) = guard.after_commit(caller, &key, &output).await {
                tracing::warn!(error = %err.reason(), "flow guard failed after commit");
            }
        }

        Ok(output)
    }

    async fn run_rollbacks(mut hooks: Vec<RollbackFuture>) {
        while let Some(hook) = hooks.pop() {
            if let Err(err) = hook.await {
                tracing::warn!(error = %err.reason(), "flow rollback cleanup failed");
            }
        }
    }

    /// Internal failures are logged with their detail, which never reaches the caller.
    fn log(key: &F::Key, err: &FlowError) {
        match err {
            FlowError::Failed(e) => tracing::error!(?key, error = %e.reason(), "flow failed"),
            other => tracing::info!(?key, error = %other, "flow rejected the request"),
        }
    }
}
