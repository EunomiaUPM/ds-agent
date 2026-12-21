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
use axum::http::StatusCode;
use chrono::Utc;
use urn::Urn;
use ymir_client::http_client;
use ymir_client::ClientExt;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, HostSetConfigTrait, Transport};
use ymir_core::errors::{Errors, Outcome, PetitionFailure};
use ymir_vault::VaultTrait;

use crate::facades::agreement::{
    AgreementFacadeTrait, AgreementState, HeldAgreement, StoredAgreement,
};
use crate::facades::service_headers::service_headers;

/// Reads agreements from the management API of the negotiation process, which hosts them.
pub struct AgreementRemoteFacade {
    agreements_url: String,
    /// Where the deployment's service token is read, at each call.
    vault: Arc<dyn VaultTrait>,
}

impl AgreementRemoteFacade {
    /// Path segment of the process that mounts the agreements.
    const SERVICE: &'static str = "negotiation-agent";

    pub fn new(contracts: &ApiAddress, vault: Arc<dyn VaultTrait>) -> Self {
        Self {
            agreements_url: format!(
                "{}{}/{}/agreements",
                contracts.hosts().url(Transport::Http),
                contracts.api_path(),
                Self::SERVICE
            ),
            vault,
        }
    }
}

#[async_trait]
impl AgreementFacadeTrait for AgreementRemoteFacade {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn get_agreement(&self, agreement_id: &Urn) -> Outcome<HeldAgreement> {
        let url = format!("{}/{agreement_id}", self.agreements_url);
        let stored: StoredAgreement = http_client()
            .get_json(&url, service_headers(&*self.vault).await)
            .await?;
        stored.into_held(agreement_id, Utc::now())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn get_compiled_group(&self, agreement_id: &Urn) -> Outcome<Option<serde_json::Value>> {
        let url = format!("{}/{agreement_id}/compiled-group", self.agreements_url);
        match http_client()
            .get_json::<serde_json::Value>(&url, service_headers(&*self.vault).await)
            .await
        {
            Ok(group) => Ok(Some(group)),
            // Unpersisted or older agreements return 404, signaled as `Ok(None)` to callers.
            Err(Errors::PetitionError {
                failure: PetitionFailure::HttpStatus(StatusCode::NOT_FOUND),
                ..
            })
            | Err(Errors::MissingResourceError { .. }) => Ok(None),
            Err(err) => Err(err),
        }
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn fulfill_agreement(&self, agreement_id: &Urn) -> Outcome<()> {
        let url = format!("{}/{agreement_id}", self.agreements_url);
        let body = serde_json::json!({ "state": AgreementState::Fulfilled });
        let _: serde_json::Value = http_client()
            .put_json(&url, service_headers(&*self.vault).await, &body)
            .await?;
        Ok(())
    }
}
