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

//! Tells the connector, on a clock, of the ended transfers it has not heard of.

use std::sync::Arc;
use std::time::Duration;

use common_workers::PeriodicTaskTrait;

use crate::services::connector_uses::ConnectorUsesServiceTrait;

pub struct ConnectorReleases {
    uses: Arc<dyn ConnectorUsesServiceTrait>,
}

impl ConnectorReleases {
    const INTERVAL: Duration = Duration::from_secs(10);
    const BATCH: u64 = 100;

    pub fn new(uses: Arc<dyn ConnectorUsesServiceTrait>) -> Self {
        Self { uses }
    }
}

#[async_trait::async_trait]
impl PeriodicTaskTrait for ConnectorReleases {
    fn name(&self) -> &'static str {
        "dataplane-connector-releases"
    }

    fn every(&self) -> Duration {
        Self::INTERVAL
    }

    async fn tick(&self) {
        if let Err(e) = self.uses.catch_up(Self::BATCH).await {
            tracing::warn!(error = %e, "the connector did not hear of the ended transfers");
        }
    }
}
