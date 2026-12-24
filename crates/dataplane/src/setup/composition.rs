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

//! The dataplane as a module: its context, its doors and its workers.

use std::sync::Arc;

use axum::Router;
use common_workers::{PeriodicWorker, Workers, WorkersOnce};
use events::EventSinkTrait;
use sea_orm_migration::MigrationTrait;
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentModuleTrait, BackgroundWorker, ModuleGroup, RootContext};

use crate::config::DataplaneSettings;
use crate::data::migrations::DataplaneMigrations;
use crate::engine::dataplane_manager::dataplane_manager::DataplaneManager;
use crate::proxy::DataAccessGate;
use crate::services::dataplane_transfers::DataplaneTransferServiceTrait;
use crate::setup::admin_module::AdminModule;
use crate::setup::context::AppContext;
use crate::setup::ports::DataplanePorts;
use crate::setup::proxy_module::ProxyModule;
use crate::workers::{ConnectorReleases, KafkaRecovery};

/// Dataplane as a module of the transfer agent.
pub struct DataplaneModule {
    ctx: Arc<AppContext>,
    modules: ModuleGroup,
    /// It owns the queue the proxy writes to.
    audit: WorkersOnce,
}

impl DataplaneModule {
    pub async fn compose(
        settings: &DataplaneSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &DataplanePorts,
    ) -> Outcome<Self> {
        let (ctx, audit) = AppContext::build(settings, root, events, ports.clone()).await?;
        let modules = ModuleGroup::new("dataplane")
            .register(AdminModule::new(ctx.clone()))
            .register(ProxyModule::new(ctx.clone()));
        Ok(Self {
            ctx,
            modules,
            audit: WorkersOnce::new(vec![Box::new(audit)]),
        })
    }

    /// The manager, driven in-process by the transfer agent.
    pub fn local_manager(&self) -> Arc<DataplaneManager> {
        self.ctx.manager.clone()
    }

    /// The dataplane's transfers, for the agent that mounts it.
    pub fn transfers(&self) -> Arc<dyn DataplaneTransferServiceTrait> {
        self.ctx.transfers.clone()
    }

    /// The PEP of data access.
    pub fn gate(&self) -> Arc<DataAccessGate> {
        self.ctx.gate.clone()
    }

    /// Static, so the hosting process's migrator can list them.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        DataplaneMigrations::all()
    }
}

impl AgentModuleTrait for DataplaneModule {
    fn name(&self) -> &'static str {
        "dataplane"
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn http(&self) -> Option<(String, Router)> {
        self.modules.http()
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        let ctx = &self.ctx;
        let recovery = KafkaRecovery::new(
            ctx.repo.clone(),
            ctx.ports.connector.clone(),
            Some(ctx.keystore_lookup.clone()),
            ctx.kafka_supervisor.clone(),
        );
        let releases = ConnectorReleases::new(ctx.connector_uses.clone());
        let mut workers: Workers = vec![
            Box::new(PeriodicWorker::new(recovery)),
            Box::new(PeriodicWorker::new(releases)),
        ];
        workers.extend(self.audit.take());
        workers
    }
}
