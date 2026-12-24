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

//! The agent as a module: what it mounts, its context and its doors.

use std::sync::Arc;

use axum::Router;
use connector_api::ActiveTransferGuard;
use dataplane::setup::DataplaneModule;
use events::EventSinkTrait;
use sea_orm_migration::MigrationTrait;
use tonic::service::RoutesBuilder;
use ymir_core::errors::Outcome;
use ymir_module_loader::{AgentModuleTrait, BackgroundWorker, ModuleGroup, RootContext};

use crate::SERVICE_NAME;
use crate::config::AgentSettings;
use crate::protocols::dsp::setup::DspModule;
use crate::setup::admin_module::AdminModule;
use crate::setup::context::AppContext;
use crate::setup::dataflows_module::DataflowsModule;
use crate::setup::dataplane_links::DataplaneLinks;
use crate::setup::extensions::AgentExtensions;
use crate::setup::ports::AgentPorts;

/// Transfer agent as a module, with the dataplane it mounts.
pub struct AgentModule {
    modules: ModuleGroup,
    active_transfers: Arc<dyn ActiveTransferGuard>,
}

impl AgentModule {
    pub async fn compose(
        settings: &AgentSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &AgentPorts,
        extensions: &AgentExtensions,
    ) -> Outcome<Self> {
        // What it mounts.
        let (dataplane_ports, links) = DataplaneLinks::compose(root, ports, extensions);
        let dataplane = DataplaneModule::compose(
            &settings.dataplane(),
            root,
            events.clone(),
            &dataplane_ports,
        )
        .await?;
        let facade = links.facade(&dataplane, &extensions.points)?;

        // The context.
        let ctx = AppContext::build(
            settings,
            root,
            events,
            ports.clone(),
            facade,
            extensions.points.dataplanes.unenforced(),
        );

        // The doors.
        let links = links.into_dsp(&ctx, &dataplane);
        let dataflows = links.dataflows.clone();
        let active_transfers = dataplane.active_transfer_guard();
        let mut modules = ModuleGroup::new(SERVICE_NAME)
            .register(DspModule::compose(ctx.clone(), &extensions.frozen, links)?)
            .register(AdminModule::new(ctx));
        if let Some(dataflows) = dataflows {
            modules = modules.register(DataflowsModule::new(dataflows));
        }
        Ok(Self {
            modules: modules.register(dataplane),
            active_transfers,
        })
    }

    /// Keeps the connectors with transfers under way from being deleted.
    pub fn active_transfer_guard(&self) -> Arc<dyn ActiveTransferGuard> {
        self.active_transfers.clone()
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

impl AgentModuleTrait for AgentModule {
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

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        self.modules.workers()
    }
}
