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

//! The agreement contract over the API of the process that hosts the agreements.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use common_access::AgentClient;
use common_dsp::routes::negotiation;
use urn::Urn;
use ymir_core::config::address::ApiAddress;
use ymir_core::errors::Outcome;
use ymir_http::routes::fill;
use ymir_vault::VaultTrait;

use crate::{AgreementFacadeTrait, AgreementState, HeldAgreement, StoredAgreement};

/// Reads agreements from the management API of the negotiation process, which hosts them.
pub struct AgreementRemoteFacade {
    client: AgentClient,
}

impl AgreementRemoteFacade {
    /// Path segment of the process that mounts the agreements.
    const SERVICE: &'static str = "/negotiation-agent";

    pub fn new(contracts: &ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        let prefix = format!("{}{}", Self::SERVICE, negotiation::agreements::PREFIX);
        Self {
            client: AgentClient::new(contracts, &prefix, vault),
        }
    }

    fn by_id(agreement_id: &Urn) -> String {
        fill(negotiation::entity::BY_ID, agreement_id.as_str())
    }
}

#[async_trait]
impl AgreementFacadeTrait for AgreementRemoteFacade {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn get_agreement(&self, agreement_id: &Urn) -> Outcome<HeldAgreement> {
        let stored: StoredAgreement = self.client.get(&Self::by_id(agreement_id)).await?;
        stored.into_held(agreement_id, Utc::now())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn get_compiled_group(&self, agreement_id: &Urn) -> Outcome<Option<serde_json::Value>> {
        let path = fill(
            negotiation::agreements::COMPILED_GROUP,
            agreement_id.as_str(),
        );
        self.client.find(&path).await
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn fulfill_agreement(&self, agreement_id: &Urn) -> Outcome<()> {
        let body = serde_json::json!({
            "state": AgreementState::Fulfilled,
            "reason": AgreementState::USES_EXHAUSTED,
        });
        self.client.put(&Self::by_id(agreement_id), &body).await
    }
}
