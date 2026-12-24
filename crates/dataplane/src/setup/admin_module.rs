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

//! The door of the agent's users: the control API, `{api}/transfer-agent/dataplane`.

use std::sync::Arc;

use axum::Router;
use common_access::Access;
use common_dsp::routes::dataplane;
use ymir_core::config::address::{AddressConfigTrait, HostSetConfigTrait, Transport};
use ymir_module_loader::AgentModuleTrait;

use crate::http::dataplane_info::DataPlaneProcessesRouter;
use crate::http::dataplane_transfer_logs::DataplaneTransferLogsRouter;
use crate::http::transfer_events::TransferEventsRouter;
use crate::setup::context::AppContext;

pub struct AdminModule {
    ctx: Arc<AppContext>,
}

impl AdminModule {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// Mount prefix under the API of the transfer agent.
    fn base_path(&self) -> String {
        let api = self.ctx.config.address().api_path();
        format!("{api}/transfer-agent/dataplane")
    }
}

impl AgentModuleTrait for AdminModule {
    fn name(&self) -> &'static str {
        "dataplane-admin"
    }

    /// Transfer processes with their logs and events, and the global event lookup.
    fn http(&self) -> Option<(String, Router)> {
        let ctx = &self.ctx;
        // Where the proxy of a process is announced.
        let public_url = ctx.config.address().hosts.url(Transport::Http);
        let events = TransferEventsRouter::new(ctx.transfer_events.clone());
        let processes = Router::new()
            .merge(DataPlaneProcessesRouter::new(ctx.transfers.clone(), public_url).router())
            .merge(DataplaneTransferLogsRouter::new(ctx.transfer_logs.clone()).router())
            .merge(events.clone().dataplane_processes_sub_router());
        let router = Router::new()
            .nest(dataplane::dataplane_processes::PREFIX, processes)
            .nest(
                dataplane::transfer_events::PREFIX,
                events.events_sub_router(),
            )
            .route_layer(Access::management(ctx.oauth_validator.clone()));
        Some((self.base_path(), router))
    }
}
