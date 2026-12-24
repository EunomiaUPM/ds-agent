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

//! Uses of the connector instances, kept here until the connector hears that they ended.

use std::sync::Arc;

use connector_api::ConnectorInstanceFacadeTrait;
use tracing::warn;
use urn::Urn;
use ymir_core::errors::Outcome;

use super::ConnectorUsesServiceTrait;
use crate::data::factory_trait::DataplaneRepoTrait;
use crate::data::repo::connector_use::{ConnectorUse, ConnectorUseRepoTrait};

pub struct ConnectorUsesService {
    repo: Arc<dyn DataplaneRepoTrait>,
    connector: Arc<dyn ConnectorInstanceFacadeTrait>,
}

impl ConnectorUsesService {
    pub fn new(
        repo: Arc<dyn DataplaneRepoTrait>,
        connector: Arc<dyn ConnectorInstanceFacadeTrait>,
    ) -> Self {
        Self { repo, connector }
    }

    fn uses(&self) -> Arc<dyn ConnectorUseRepoTrait> {
        self.repo.get_connector_uses_repo()
    }

    async fn tell_end(&self, used: &ConnectorUse) -> Outcome<()> {
        self.connector
            .end_use(&used.instance, &used.transfer)
            .await?;
        self.uses().forget(&used.transfer).await
    }
}

#[async_trait::async_trait]
impl ConnectorUsesServiceTrait for ConnectorUsesService {
    /// Kept before it is told: if the process dies in between, the end is still told.
    #[tracing::instrument(level = "info", skip_all, err, fields(instance = %instance, transfer = %transfer))]
    async fn start(&self, instance: &Urn, transfer: &Urn) -> Outcome<()> {
        let used = ConnectorUse {
            transfer: transfer.clone(),
            instance: instance.clone(),
        };
        self.uses().keep(&used).await?;
        self.connector.start_use(instance, transfer).await
    }

    #[tracing::instrument(level = "info", skip_all, fields(transfer = %transfer))]
    async fn end(&self, transfer: &Urn) {
        let told = match self.uses().of_transfer(transfer).await {
            Ok(Some(used)) => self.tell_end(&used).await,
            Ok(None) => Ok(()),
            Err(e) => Err(e),
        };
        if let Err(e) = told {
            warn!(error = %e, "the connector did not hear that a transfer ended; told later");
        }
    }

    async fn catch_up(&self, limit: u64) -> Outcome<usize> {
        let ended = self.uses().ended(limit).await?;
        for used in &ended {
            self.tell_end(used).await?;
        }
        Ok(ended.len())
    }
}
