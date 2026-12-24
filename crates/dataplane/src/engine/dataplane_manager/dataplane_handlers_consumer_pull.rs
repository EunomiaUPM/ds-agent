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

use crate::config::DataplaneSettings;
use crate::engine::dataplane_manager::dataplane_commands::{
    DataplaneCommand, DataplaneCommandStateMachine,
};
use crate::engine::dataplane_manager::dataplane_context::DataplaneContext;
use crate::engine::dataplane_manager::dataplane_driver_factory::DataplaneDriverFactoryTrait;
use crate::entities::dataplane_transfers::TransferState;
use crate::services::dataplane_transfers::DataplaneTransferServiceTrait;
use crate::signals::DataplaneSignalSender;
use connector_api::ConnectorInstanceFacadeTrait;
use std::sync::Arc;
use ymir_core::errors::Outcome;
use ymir_keystore::SecretStoreTrait;

pub struct DataplaneHandlerConsumerPull {
    dataplane_service: Arc<dyn DataplaneTransferServiceTrait>,
    connector_service: Arc<dyn ConnectorInstanceFacadeTrait>,
    config: Arc<DataplaneSettings>,
    secret_store: Option<Arc<dyn SecretStoreTrait>>,
    driver_factory: Arc<dyn DataplaneDriverFactoryTrait>,
    signals: DataplaneSignalSender,
}

impl DataplaneHandlerConsumerPull {
    pub fn new(
        dataplane_service: Arc<dyn DataplaneTransferServiceTrait>,
        connector_service: Arc<dyn ConnectorInstanceFacadeTrait>,
        config: Arc<DataplaneSettings>,
        secret_store: Option<Arc<dyn SecretStoreTrait>>,
        driver_factory: Arc<dyn DataplaneDriverFactoryTrait>,
    ) -> Self {
        Self {
            dataplane_service,
            connector_service,
            config,
            secret_store,
            driver_factory,
            signals: DataplaneSignalSender::noop(),
        }
    }

    pub fn with_signals(mut self, signals: DataplaneSignalSender) -> Self {
        self.signals = signals;
        self
    }

    async fn run_configuring(&self, context: DataplaneContext) -> Outcome<DataplaneContext> {
        let ctx = self.configure_driver(context).await?;
        let ctx = self.set_auth(ctx).await?;
        let ctx = self.set_ready(ctx).await?;
        self.set_started(ctx).await
    }
}

#[async_trait::async_trait]
impl DataplaneCommandStateMachine for DataplaneHandlerConsumerPull {
    fn handler_name(&self) -> &'static str {
        "ConsumerPull"
    }
    fn dataplane_service(&self) -> Arc<dyn DataplaneTransferServiceTrait> {
        self.dataplane_service.clone()
    }
    fn connector_service(&self) -> Arc<dyn ConnectorInstanceFacadeTrait> {
        self.connector_service.clone()
    }
    fn settings(&self) -> Arc<DataplaneSettings> {
        self.config.clone()
    }
    fn secret_store(&self) -> Option<Arc<dyn SecretStoreTrait>> {
        self.secret_store.clone()
    }
    fn driver_factory(&self) -> Arc<dyn DataplaneDriverFactoryTrait> {
        self.driver_factory.clone()
    }
    fn signal_sender(&self) -> DataplaneSignalSender {
        self.signals.clone()
    }

    fn accepts_command(&self, command: &DataplaneCommand, context: &DataplaneContext) -> bool {
        match command {
            DataplaneCommand::SetInit(_)
            | DataplaneCommand::GetAssociated(_)
            | DataplaneCommand::SetConfiguring(_)
            | DataplaneCommand::SetStopped(_)
            | DataplaneCommand::SetTerminating(_) => true,
            DataplaneCommand::SetStarted(_) => {
                context.dataplane_process().inner.state == TransferState::Stopped
            }
            _ => false,
        }
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(handler = self.handler_name()))]
    async fn set_init(&self, context: DataplaneContext) -> Outcome<DataplaneContext> {
        Ok(context)
    }
    #[tracing::instrument(level = "info", skip_all, err, fields(handler = self.handler_name()))]
    async fn set_configuring(&self, context: DataplaneContext) -> Outcome<DataplaneContext> {
        match self.run_configuring(context.clone()).await {
            Ok(ctx) => Ok(ctx),
            Err(e) => {
                let err_msg = e.to_string();
                self.emit_failed(&context, "DATAPLANE_CONFIGURE_FAILED", err_msg.clone());
                let _ = self
                    .terminate_process_with_reason(
                        context,
                        format!("Configuration failed [DATAPLANE_CONFIGURE_FAILED]: {err_msg}"),
                    )
                    .await;
                Err(e)
            }
        }
    }
}
