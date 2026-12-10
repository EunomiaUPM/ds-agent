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

//! Management plane of the transfer agent: the `{api}/transfer-agent` HTTP API and its
//! gRPC mirror.

use std::sync::Arc;

use axum::Router;
use tonic::service::RoutesBuilder;
use ymir_config::traits::ApiConfigTrait;
use ymir_config::traits::CommonConfigTrait;
use ymir_module_loader::service_module::ServiceModuleTrait;

use crate::grpc::api::FILE_DESCRIPTOR_SET;
use crate::grpc::api::transfer_messages::transfer_messages_ref_server::TransferMessagesRefServer;
use crate::grpc::api::transfer_processes::transfer_processes_ref_server::TransferProcessesRefServer;
use crate::grpc::transfer_messages::TransferMessagesGrpc;
use crate::grpc::transfer_process::TransferProcessGrpc;
use crate::http::TransferHttpRouter;
use crate::http::transfer_message_router::TransferMessageRouter;
use crate::http::transfer_process_router::TransferProcessRouter;
use crate::setup::context::AppContext;
use crate::{LEGACY_SERVICE_ALIAS, SERVICE_NAME};
use common::routes::transfer as routes;

pub struct TransferAdminModule {
    ctx: Arc<AppContext>,
}

impl TransferAdminModule {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// Canonical mount prefix of this agent's management API, e.g. `/api/v1/transfer-agent`.
    fn base_path(&self) -> String {
        format!(
            "{}/{SERVICE_NAME}",
            self.ctx.config.common().get_api_version()
        )
    }

    /// Backwards-compatible mount prefix, e.g. `/api/v1/transfer-agent-ref`.
    fn legacy_path(&self) -> String {
        format!(
            "{}/{LEGACY_SERVICE_ALIAS}",
            self.ctx.config.common().get_api_version()
        )
    }
}

impl ServiceModuleTrait for TransferAdminModule {
    fn name(&self) -> &'static str {
        "transfer-admin"
    }

    fn http(&self) -> Option<(String, Router)> {
        let process_router = Router::new().nest(
            routes::transfer_processes::PREFIX,
            TransferProcessRouter::new(self.ctx.clone()).router(),
        );
        let message_router = Router::new().nest(
            routes::transfer_messages::PREFIX,
            TransferMessageRouter::new(self.ctx.clone()).router(),
        );
        let router = TransferHttpRouter::build(
            process_router,
            message_router,
            self.ctx.oauth_validator.clone(),
        );
        let combined = Router::new()
            .nest(&self.base_path(), router.clone())
            .nest(&self.legacy_path(), router);
        Some((String::new(), combined))
    }

    fn grpc(&self, routes: &mut RoutesBuilder) {
        routes
            .add_service(TransferProcessesRefServer::new(TransferProcessGrpc::new(
                self.ctx.clone(),
            )))
            .add_service(TransferMessagesRefServer::new(TransferMessagesGrpc::new(
                self.ctx.clone(),
            )));
    }

    fn grpc_descriptors(&self) -> Vec<&'static [u8]> {
        vec![FILE_DESCRIPTOR_SET]
    }
}
