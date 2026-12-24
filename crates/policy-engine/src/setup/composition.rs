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

//! Freezes the extensions of a process once, ours deciding, with the operands of the configured
//! gRPC services.

use std::sync::Arc;

use chrono::TimeDelta;
use common_extensions::{ExtensionContext, ExtensionsConfig, Freezer};
use policy_core::{AgreementLimits, FrozenExtensions};
use serde::Serialize;
use serde_json::Value;
use ymir_core::errors::{Errors, Outcome};
use ymir_module_loader::RootContext;

use crate::remote::grpc::GrpcExtensions;
use crate::PolicyEngine;

/// The `extensions` section, the whole config as the pieces read their own section from it, and
/// how long an agreement may hold, for the agents that compile offers.
pub struct EngineSettings {
    extensions: ExtensionsConfig,
    sections: Value,
    max_duration: Option<TimeDelta>,
}

impl EngineSettings {
    pub fn new(config: &impl Serialize, extensions: &ExtensionsConfig) -> Outcome<Self> {
        let sections = serde_json::to_value(config)
            .map_err(|e| Errors::crazy("config does not serialize").with_source(e))?;
        Ok(Self {
            extensions: extensions.clone(),
            sections,
            max_duration: None,
        })
    }

    /// Offers are compiled against the longest an agreement holds.
    pub fn with_limits(mut self, limits: &AgreementLimits) -> Outcome<Self> {
        self.max_duration = Some(limits.longest()?);
        Ok(self)
    }

    pub fn extensions(&self) -> &ExtensionsConfig {
        &self.extensions
    }
}

impl PolicyEngine {
    /// Freezes the points every agent shares; a gRPC service that does not answer stops the boot.
    pub async fn compose(
        settings: &EngineSettings,
        root: &RootContext,
    ) -> Outcome<FrozenExtensions> {
        Ok(Self::compose_with(settings, root, |_| ()).await?.0)
    }

    /// Like `compose`, plus the points of the agent that boots, frozen by `more` into the same
    /// catalogue.
    pub async fn compose_with<T>(
        settings: &EngineSettings,
        root: &RootContext,
        more: impl FnOnce(&mut Freezer) -> T,
    ) -> Outcome<(FrozenExtensions, T)> {
        let remote = GrpcExtensions::describe(&settings.extensions.grpc).await?;
        let (frozen, more) = FrozenExtensions::freeze_remote(
            ExtensionContext::new(Arc::new(root.clone()), settings.sections.clone()),
            settings.extensions.clone(),
            remote,
            |tables| Arc::new(PolicyEngine::new(tables)),
            more,
        )?;
        let frozen = match settings.max_duration {
            Some(max) => frozen.with_max_duration(max),
            None => frozen,
        };
        Ok((frozen, more))
    }
}
