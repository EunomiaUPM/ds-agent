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

//! The connector as a module: its context, its contract and its door, `{api}/connector`.

use std::sync::Arc;

use axum::Router;
use common_access::Access;
use common_dsp::routes::connector;
use connector_api::ConnectorInstanceFacadeTrait;
use events::EventSinkTrait;
use sea_orm_migration::MigrationTrait;
use ymir_core::config::address::AddressConfigTrait;
use ymir_module_loader::{AgentModuleTrait, RootContext};

use crate::config::ConnectorSettings;
use crate::data::migrations::ConnectorMigrations;
use crate::facades::local::ConnectorInstanceLocalFacade;
use crate::http::connector_instance::ConnectorInstanceRouter;
use crate::http::connector_template::ConnectorTemplateRouter;
use crate::setup::context::AppContext;
use crate::setup::ports::ConnectorPorts;

/// Connector as a module of the catalog agent.
pub struct ConnectorModule {
    ctx: Arc<AppContext>,
}

impl ConnectorModule {
    pub fn compose(
        settings: &ConnectorSettings,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
        ports: &ConnectorPorts,
    ) -> Self {
        Self {
            ctx: AppContext::build(settings, root, events, ports.clone()),
        }
    }

    /// The published contract, for the agents of the process.
    pub fn facade(&self) -> Arc<dyn ConnectorInstanceFacadeTrait> {
        Arc::new(ConnectorInstanceLocalFacade::new(
            self.ctx.instances.clone(),
        ))
    }

    /// Static, so the hosting process's migrator can list them.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        ConnectorMigrations::all()
    }
}

impl AgentModuleTrait for ConnectorModule {
    fn name(&self) -> &'static str {
        "connector"
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn http(&self) -> Option<(String, Router)> {
        let ctx = &self.ctx;
        let router = Router::new()
            .nest(
                connector::templates::PREFIX,
                ConnectorTemplateRouter::new(ctx.templates.clone()).router(),
            )
            .nest(
                connector::instances::PREFIX,
                ConnectorInstanceRouter::new(ctx.instances.clone()).router(),
            )
            .route_layer(Access::management(ctx.oauth_validator.clone()));
        let prefix = format!("{}/connector", ctx.config.address().api_path());
        Some((prefix, router))
    }
}
