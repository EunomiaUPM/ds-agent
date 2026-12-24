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

use std::any::type_name;
use std::sync::Arc;

use common_extensions::Origin;
use common_validation::{registry, Stage, ValidationRegistry, Validator};
use serde_json::Value;
use ymir_core::errors::{Errors, Outcome};
use ymir_data::repo::sea_orm::{UnitOfWork, UnitOfWorkFactoryTrait};

use crate::checkpoint::{CheckpointExtensions, CheckpointRule, RuleOn};
use crate::{
    DspMessage, FlowAdapterTrait, FlowCx, FlowError, FlowGuardTrait, FlowTrait, GuardVerdict,
    PolicyStageTrait, RollbackFuture,
};

/// A flow with its rules, unit of work factory and guards.
pub struct FlowRunner<F: FlowTrait> {
    flow: Arc<F>,
    input_rules: Arc<ValidationRegistry<F::Key, F::Input>>,
    fact_rules: Arc<ValidationRegistry<F::Key, F::Facts>>,
    reply_rules: Option<Arc<ValidationRegistry<F::Key, Value>>>,
    message_rules: Option<Arc<ValidationRegistry<F::Key, DspMessage>>>,
    uow: Arc<dyn UnitOfWorkFactoryTrait>,
    guards: Vec<Arc<dyn FlowGuardTrait<F>>>,
    policy: Option<Arc<dyn PolicyStageTrait<F>>>,
}

/// How one pass over the stages ended, when it did not fail.
enum Pass<O> {
    Done(O),
    /// The facts changed before `apply` wrote; nothing is left of this pass.
    Stale(Errors),
}

/// Builder of a [`FlowRunner`]; both rule registries are required so no stage is skipped.
pub struct FlowRunnerBuilder<F: FlowTrait> {
    runner: FlowRunner<F>,
}

impl<F: FlowTrait> FlowRunnerBuilder<F> {
    /// Rules for the peer's answer to `send`.
    pub(crate) fn reply_rules(mut self, rules: Arc<ValidationRegistry<F::Key, Value>>) -> Self {
        self.runner.reply_rules = Some(rules);
        self
    }

    /// Rules on the message as the peer sent it.
    fn message_rules(mut self, rules: Arc<ValidationRegistry<F::Key, DspMessage>>) -> Self {
        self.runner.message_rules = Some(rules);
        self
    }

    /// Adds a guard; guards run in the order they are added.
    pub fn guard(mut self, guard: Arc<dyn FlowGuardTrait<F>>) -> Self {
        self.runner.guards.push(guard);
        self
    }

    /// The last stage of every checkpoint, after the fact rules and before `send`.
    pub fn policy(mut self, stage: Arc<dyn PolicyStageTrait<F>>) -> Self {
        self.runner.policy = Some(stage);
        self
    }

    pub fn build(self) -> FlowRunner<F> {
        self.runner
    }
}

impl<F: FlowTrait> FlowRunner<F> {
    /// Passes over a message whose facts keep changing, before answering with the conflict.
    const MAX_PASSES: usize = 3;

    /// Wiring by hand, for `from_checkpoints` and the runner's own tests.
    pub(crate) fn builder(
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
                message_rules: None,
                uow,
                guards: Vec::new(),
                policy: None,
            },
        }
    }

    /// A runner whose rules are those of the frozen checkpoints of `F`; each checkpoint key
    /// validates even with no rule, and a key without checkpoint is rejected. Replies and messages
    /// are checked only if some rule is on them.
    pub fn from_checkpoints(
        flow: Arc<F>,
        uow: Arc<dyn UnitOfWorkFactoryTrait>,
        frozen: &CheckpointExtensions,
    ) -> Outcome<FlowRunnerBuilder<F>> {
        let input = ValidationRegistry::new("checkpoint.input");
        let facts = ValidationRegistry::new("checkpoint.facts");
        let reply = ValidationRegistry::new("checkpoint.reply");
        let message = ValidationRegistry::new("checkpoint.message");
        let mut any_reply = false;
        let mut any_message = false;
        let mut found = false;
        for checkpoint in frozen.of_flow::<F>() {
            let key = checkpoint
                .key
                .downcast_ref::<F::Key>()
                .cloned()
                .ok_or_else(|| Self::mismatch(checkpoint.name, "key"))?;
            input.register(
                key.clone(),
                Stage::Shape,
                Validator::new(),
                registry::Origin::Core,
            );
            facts.register(
                key.clone(),
                Stage::Shape,
                Validator::new(),
                registry::Origin::Core,
            );
            reply.register(
                key.clone(),
                Stage::Shape,
                Validator::new(),
                registry::Origin::Core,
            );
            message.register(
                key.clone(),
                Stage::Shape,
                Validator::new(),
                registry::Origin::Core,
            );
            for (rule, origin) in frozen.rules_of(checkpoint.name) {
                let origin = Self::rule_origin(origin);
                match rule.on {
                    RuleOn::Input => input.register(
                        key.clone(),
                        rule.stage,
                        Self::shared(checkpoint.name, rule)?,
                        origin,
                    ),
                    RuleOn::Facts => facts.register(
                        key.clone(),
                        rule.stage,
                        Self::shared(checkpoint.name, rule)?,
                        origin,
                    ),
                    RuleOn::Message => {
                        any_message = true;
                        message.register(
                            key.clone(),
                            rule.stage,
                            Self::shared(checkpoint.name, rule)?,
                            origin,
                        )
                    }
                    RuleOn::Reply => {
                        any_reply = true;
                        reply.register(
                            key.clone(),
                            rule.stage,
                            Self::shared(checkpoint.name, rule)?,
                            origin,
                        )
                    }
                };
            }
            found = true;
        }
        if !found {
            return Err(Errors::crazy(format!(
                "no checkpoint declares the flow {}",
                type_name::<F>()
            )));
        }
        let mut builder = Self::builder(flow, uow, Arc::new(input), Arc::new(facts));
        if any_reply {
            builder = builder.reply_rules(Arc::new(reply));
        }
        if any_message {
            builder = builder.message_rules(Arc::new(message));
        }
        Ok(builder)
    }

    /// The frozen validator, shared by every runner built from it.
    fn shared<S: 'static>(checkpoint: &str, rule: &CheckpointRule) -> Outcome<Validator<S>> {
        let validator = rule
            .validator
            .clone()
            .downcast::<Validator<S>>()
            .map_err(|_| Self::mismatch(checkpoint, rule.subject))?;
        Ok(Validator::new().rule(move |subject: &S| validator.validate(subject)))
    }

    /// Ds-agent's own rules are core; a package's rules answer with its name.
    fn rule_origin(origin: &Origin) -> registry::Origin {
        match origin {
            Origin::Core => registry::Origin::Core,
            Origin::Package { name, version } => {
                registry::Origin::profile(format!("{name}@{version}"))
            }
        }
    }

    /// Cannot happen after a freeze, which checks every type.
    fn mismatch(checkpoint: &str, what: &str) -> Errors {
        Errors::crazy(format!(
            "checkpoint {checkpoint} does not fit {}: {what}",
            type_name::<F>()
        ))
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

    /// Checks the input and runs it, again when the facts changed meanwhile.
    #[tracing::instrument(level = "info", skip_all, err(Display), fields(key = ?self.flow.key(&input)))]
    pub async fn run(&self, caller: &F::Caller, input: F::Input) -> Result<F::Output, FlowError> {
        let key = self.flow.key(&input);
        self.input_rules
            .validate(&key, &input)
            .map_err(FlowError::from_violations)?;
        self.check_message(caller, &key, &input)?;

        for _ in 1..Self::MAX_PASSES {
            match self.pass(caller, &key, input.clone()).await? {
                Pass::Done(output) => return Ok(output),
                Pass::Stale(err) => {
                    tracing::info!(?key, reason = %err.reason(), "facts changed, running again")
                }
            }
        }
        match self.pass(caller, &key, input).await? {
            Pass::Done(output) => Ok(output),
            Pass::Stale(err) => Err(err.into()),
        }
    }

    /// The rules of the packages, on the message alone; nothing is built when there are none.
    fn check_message(
        &self,
        caller: &F::Caller,
        key: &F::Key,
        input: &F::Input,
    ) -> Result<(), FlowError> {
        let Some(rules) = &self.message_rules else {
            return Ok(());
        };
        let message = self
            .flow
            .heard(caller, input)
            .ok_or_else(|| Self::mismatch(&format!("{key:?}"), "it heard no message"))?;
        rules
            .validate(key, &message)
            .map_err(FlowError::from_violations)
    }

    /// Runs `load` and `send` outside any SQL transaction, opening `uow.begin()` strictly around `apply`.
    async fn pass(
        &self,
        caller: &F::Caller,
        key: &F::Key,
        input: F::Input,
    ) -> Result<Pass<F::Output>, FlowError> {
        let read_uow = UnitOfWork::autocommit();
        let read_cx = FlowCx {
            caller,
            uow: &read_uow,
        };
        let facts = self.flow.load(&read_cx, input).await?;

        let mut rollback_hooks: Vec<RollbackFuture> = Vec::new();
        if let Some(hook) = self.flow.on_rollback(caller, key, &facts) {
            rollback_hooks.push(hook);
        }

        for guard in &self.guards {
            match guard.after_load(&read_cx, key, &facts).await {
                Ok(GuardVerdict::Continue) => {
                    if let Some(hook) = guard.after_rollback(caller, key, &facts) {
                        rollback_hooks.push(hook);
                    }
                }
                Ok(GuardVerdict::Replay(output)) => return Ok(Pass::Done(output)),
                Err(err) => {
                    Self::run_rollbacks(rollback_hooks).await;
                    return Err(err);
                }
            }
        }

        if let Err(violations) = self.fact_rules.validate(key, &facts) {
            Self::run_rollbacks(rollback_hooks).await;
            return Err(FlowError::from_violations(violations));
        }

        if let Some(stage) = &self.policy {
            if let Err(violations) = stage.authorize(caller, key, &facts).await {
                Self::run_rollbacks(rollback_hooks).await;
                return Err(FlowError::Denied(violations));
            }
        }

        let reply_from_peer = match self.flow.send(&read_cx, &facts).await {
            Ok(reply) => reply,
            Err(err) => {
                Self::run_rollbacks(rollback_hooks).await;
                return Err(err.into());
            }
        };

        if let (Some(reply), Some(rules)) = (&reply_from_peer, &self.reply_rules) {
            if let Err(violations) = rules.validate(key, reply) {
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
                if self.flow.is_stale(&err) {
                    return Ok(Pass::Stale(err));
                }
                return Err(err.into());
            }
        };

        if let Err(err) = uow.commit().await {
            Self::run_rollbacks(rollback_hooks).await;
            return Err(err.into());
        }
        drop(rollback_hooks);

        for guard in &self.guards {
            if let Err(err) = guard.after_commit(caller, key, &output).await {
                tracing::warn!(error = %err.reason(), "flow guard failed after commit");
            }
        }

        Ok(Pass::Done(output))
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
