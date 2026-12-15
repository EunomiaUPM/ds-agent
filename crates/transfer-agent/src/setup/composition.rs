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

use axum::Router;
use common::config::services::TransferConfig;
use dataplane::setup::DataplaneModule;
use events::EventSinkTrait;
use policy_api::setup::FrozenExtensions;
use sea_orm_migration::MigrationTrait;
use std::sync::Arc;
use tonic::service::RoutesBuilder;
use ymir_core::errors::Outcome;
use ymir_module_loader::module_group::ModuleGroup;
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::service_module::ServiceModuleTrait;

use crate::SERVICE_NAME;
use crate::protocols::dsp::setup::DspModule;
use crate::services::dataflows::DataflowService;
use crate::setup::admin_module::TransferAdminModule;
use crate::setup::context::AppContext;
use crate::setup::dataflows_module::DataflowsModule;
use crate::setup::ports::TransferPorts;

/// Transfer agent as a module, with the dataplane it registers.
pub struct TransferAgentModule {
    modules: ModuleGroup,
}

impl TransferAgentModule {
    /// Builds the agent on the shared root context, the given ports and the frozen extensions.
    pub fn compose(
        config: &TransferConfig,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &TransferPorts,
        extensions: &FrozenExtensions,
    ) -> Outcome<Self> {
        let ctx = AppContext::build(config, root, events, ports.clone());
        let mut modules = ModuleGroup::new(SERVICE_NAME)
            .register(DspModule::new(ctx.clone(), extensions)?)
            .register(TransferAdminModule::new(ctx.clone()));
        if let Some(dataflows) = DataflowService::open(ctx) {
            modules = modules.register(DataflowsModule::new(dataflows));
        }
        if let Some(dataplane) = ports.dataplane_module() {
            modules = modules.register(dataplane);
        }
        Ok(Self { modules })
    }

    /// Transfer then its dataplane.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        [
            crate::data::sea_orm::migrations::get_migrations(),
            DataplaneModule::migrations(),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

impl ServiceModuleTrait for TransferAgentModule {
    fn name(&self) -> &'static str {
        SERVICE_NAME
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn http(&self) -> Option<(String, Router)> {
        self.modules.http()
    }

    fn grpc(&self, routes: &mut RoutesBuilder) {
        self.modules.grpc(routes);
    }

    fn grpc_descriptors(&self) -> Vec<&'static [u8]> {
        self.modules.grpc_descriptors()
    }

    fn workers(&self) -> Vec<Box<dyn ymir_module_loader::workers::BackgroundWorker>> {
        self.modules.workers()
    }
}
