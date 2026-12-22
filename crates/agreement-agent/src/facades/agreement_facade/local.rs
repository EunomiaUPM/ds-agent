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

//! Agreements read straight from the agreement service, as the system user (any agreement).

use std::sync::Arc;

use chrono::Utc;
use common_access::facades::agreement::{
    AgreementFacadeTrait, AgreementState, HeldAgreement, StoredAgreement,
};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;

use crate::entities::agreement::EditAgreementDto;
use crate::services::agreement::AgreementServiceTrait;

/// The agreements for the agents sharing their process.
pub struct AgreementLocalFacade {
    agreements: Arc<dyn AgreementServiceTrait>,
}

impl AgreementLocalFacade {
    pub fn new(agreements: Arc<dyn AgreementServiceTrait>) -> Self {
        Self { agreements }
    }
}

#[async_trait::async_trait]
impl AgreementFacadeTrait for AgreementLocalFacade {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn get_agreement(&self, agreement_id: &Urn) -> Outcome<HeldAgreement> {
        let row = self
            .agreements
            .get_one(&UserInfo::system(), agreement_id)
            .await?
            .inner;
        StoredAgreement {
            id: row.id,
            target: row.target,
            provider_participant_id: row.provider_participant_id,
            consumer_participant_id: row.consumer_participant_id,
            agreement_content: row.agreement_content,
            state: row.state,
            signed_at: row.signed_at.map(|t| t.to_utc()),
            valid_until: row.valid_until.map(|t| t.to_utc()),
        }
        .into_held(agreement_id, Utc::now())
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn get_compiled_group(&self, agreement_id: &Urn) -> Outcome<Option<serde_json::Value>> {
        let Some(group) = self.agreements.compiled_group(agreement_id).await? else {
            return Ok(None);
        };
        serde_json::to_value(group)
            .map(Some)
            .map_err(|e| Errors::crazy(format!("compiled group serialization failed: {e}")))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "agreement"))]
    async fn fulfill_agreement(&self, agreement_id: &Urn) -> Outcome<()> {
        let edit = EditAgreementDto {
            state: AgreementState::Fulfilled,
            reason: Some("uses exhausted".into()),
            materialize_policy_group: false,
        };
        self.agreements
            .edit(&UserInfo::system(), agreement_id, &edit)
            .await?;
        Ok(())
    }
}
