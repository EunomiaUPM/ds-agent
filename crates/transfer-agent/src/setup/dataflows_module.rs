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

//! The door of another control plane: `/dataflows`, when the configuration opens our native data
//! plane to it.

use std::sync::Arc;

use axum::Router;
use ymir_module_loader::AgentModuleTrait;

use crate::http::dataflows::DataflowRouter;
use crate::services::dataflows::DataflowServiceTrait;

pub struct DataflowsModule {
    service: Arc<dyn DataflowServiceTrait>,
}

impl DataflowsModule {
    pub fn new(service: Arc<dyn DataflowServiceTrait>) -> Self {
        Self { service }
    }
}

impl AgentModuleTrait for DataflowsModule {
    fn name(&self) -> &'static str {
        "dataflows"
    }

    fn http(&self) -> Option<(String, Router)> {
        tracing::warn!("/dataflows served without caller authentication (D8)");
        let router = DataflowRouter::new(self.service.clone()).router();
        Some(("/dataflows".to_string(), router))
    }
}
