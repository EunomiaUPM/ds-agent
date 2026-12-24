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

//! In-process adapter over the connector service.

use std::sync::Arc;

use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

use crate::services::connector_instance::ConnectorInstanceServiceTrait;
use connector_api::{ConnectorInstanceDto, ConnectorInstanceFacadeTrait};

/// Instances read straight from the connector service, when it shares the process.
pub struct ConnectorInstanceLocalFacade {
    service: Arc<dyn ConnectorInstanceServiceTrait>,
}

impl ConnectorInstanceLocalFacade {
    pub fn new(service: Arc<dyn ConnectorInstanceServiceTrait>) -> Self {
        Self { service }
    }
}

#[async_trait::async_trait]
impl ConnectorInstanceFacadeTrait for ConnectorInstanceLocalFacade {
    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(peer.service = "connector")
    )]
    async fn get_instance_by_id(&self, id: &Urn) -> Outcome<Option<ConnectorInstanceDto>> {
        self.service
            .get_instance_by_id(&UserInfo::system(), id)
            .await
    }

    #[tracing::instrument(
        level = "info",
        skip_all,
        err,
        fields(peer.service = "connector")
    )]
    async fn get_instance_by_distribution(
        &self,
        distribution_id: &Urn,
    ) -> Outcome<Option<ConnectorInstanceDto>> {
        self.service
            .get_instance_by_distribution(&UserInfo::system(), distribution_id)
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "connector"))]
    async fn start_use(&self, instance: &Urn, transfer: &Urn) -> Outcome<()> {
        let system = UserInfo::system();
        self.service.start_use(&system, instance, transfer).await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "connector"))]
    async fn end_use(&self, instance: &Urn, transfer: &Urn) -> Outcome<()> {
        let system = UserInfo::system();
        self.service.end_use(&system, instance, transfer).await
    }
}
