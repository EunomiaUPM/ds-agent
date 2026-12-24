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

//! Reads the catalog to reach the connector instance behind a distribution; without one there is
//! no transfer.

use std::str::FromStr;
use std::sync::Arc;

use common_access::facades::catalog::CatalogDistribution;
use connector_api::ConnectorInstanceDto;
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

use crate::setup::context::AppContext;

pub struct ConnectorLookup {
    ctx: Arc<AppContext>,
}

impl ConnectorLookup {
    pub fn new(ctx: Arc<AppContext>) -> Self {
        Self { ctx }
    }

    /// The instance serving `target` in `format`: its dataset and distribution in parallel, then
    /// the instance behind it.
    pub async fn for_dataset(&self, target: &Urn, format: &str) -> Outcome<ConnectorInstanceDto> {
        let catalog = &self.ctx.ports.catalog;
        let (_, distribution) = tokio::try_join!(
            catalog.get_dataset(target),
            catalog.get_distribution_by_format(target, format),
        )?;
        self.of_distribution(&distribution).await
    }

    /// The instance behind a distribution.
    pub async fn of_distribution(
        &self,
        distribution: &CatalogDistribution,
    ) -> Outcome<ConnectorInstanceDto> {
        let distribution_id = Urn::from_str(&distribution.id)?;
        self.ctx
            .ports
            .connectors
            .get_instance_by_distribution(&distribution_id)
            .await?
            // The peer gets a reason it can act on, not an internal error.
            .ok_or_else(|| {
                Errors::missing_resource(
                    distribution_id.to_string(),
                    format!("distribution {distribution_id} has no connector to serve it"),
                )
            })
    }
}
