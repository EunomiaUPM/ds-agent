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

//! The gate of an agent that is not the catalog: it asks the catalog facade.

use std::str::FromStr;
use std::sync::Arc;

use common_access::facades::catalog::{CatalogFacadeTrait, CatalogGovernance};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};

use crate::services::governance::GovernanceGateTrait;

pub struct CatalogGovernanceGate {
    catalog: Arc<dyn CatalogFacadeTrait>,
}

impl CatalogGovernanceGate {
    pub fn new(catalog: Arc<dyn CatalogFacadeTrait>) -> Self {
        Self { catalog }
    }
}

#[async_trait::async_trait]
impl GovernanceGateTrait for CatalogGovernanceGate {
    async fn grants(&self, resource: &str, peer: &str) -> Outcome<CatalogGovernance> {
        let urn = Urn::from_str(resource)
            .map_err(|_| Errors::parse(format!("{resource} is not a URN")))?;
        self.catalog.governance(&urn, peer).await
    }
}
