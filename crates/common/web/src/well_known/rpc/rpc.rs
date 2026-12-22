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

//! Implementation over the participant registry.

use std::sync::Arc;

use common_access::facades::auth::participants::ParticipantsFacadeTrait;
use common_dsp::well_known_types::{VersionPath, VersionResponse};
use ymir_client::http_client;
use ymir_client::ClientExt;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_dataspace::entities::participant;
use ymir_dataspace::ParticipantType;

use crate::well_known::rpc::{WellKnownRPCRequest, WellKnownRPCTrait, DSP_CURRENT_VERSION};

/// Looks peers up in the participant registry and fetches their version documents.
pub struct WellKnownRPCService {
    participants: Arc<dyn ParticipantsFacadeTrait>,
}

impl WellKnownRPCService {
    pub fn new(participants: Arc<dyn ParticipantsFacadeTrait>) -> Self {
        Self { participants }
    }

    /// Address of peer `participant_id` visible to `user`.
    async fn get_base_url(&self, user: &UserInfo, participant_id: &str) -> Outcome<String> {
        let participant = self
            .participants
            .get_by_id(user, participant_id.to_string())
            .await
            .map_err(|e| {
                Errors::missing_resource(participant_id, "Participant not found").with_source(e)
            })?;
        Ok(participant.base_url)
    }
}

#[async_trait::async_trait]
impl WellKnownRPCTrait for WellKnownRPCService {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dsp-peer"))]
    async fn fetch_dataspace_well_known_as(
        &self,
        user: &UserInfo,
        input: &WellKnownRPCRequest,
    ) -> Outcome<(VersionResponse, String)> {
        let participant_id = input.participant_id.clone();
        let base_url = self.get_base_url(user, &participant_id).await?;
        let url = format!("{base_url}/.well-known/dspace-version");
        let response = http_client()
            .get_json::<VersionResponse>(url.as_str(), None)
            .await?;
        Ok((response, base_url))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dsp-peer"))]
    async fn fetch_dataspace_current_path_as(
        &self,
        user: &UserInfo,
        input: &WellKnownRPCRequest,
    ) -> Outcome<VersionPath> {
        let known = self.participants.get_all(user).await.unwrap_or_default();
        if let Some(path) = federated_dsp_base(&known, &input.participant_id).await {
            return Ok(VersionPath { path });
        }
        let (wk, base_url) = self.fetch_dataspace_well_known_as(user, input).await?;

        let current = wk
            .protocol_versions
            .iter()
            .find(|p| p.version == DSP_CURRENT_VERSION)
            .ok_or_else(|| Errors::parse("Could not find protocol version"))?;
        let path = format!("{}{}", base_url, current.path);
        Ok(VersionPath { path })
    }
}

/// DSP base of `participant_id` as the authorities among `known` publish it in their federated catalog.
pub async fn federated_dsp_base(
    known: &[participant::Model],
    participant_id: &str,
) -> Option<String> {
    for authority in known
        .iter()
        .filter(|m| m.participant_type == ParticipantType::Authority)
    {
        let url = format!(
            "{}/.well-known/federated-catalog",
            authority.base_url.trim_end_matches('/')
        );
        let Ok(catalog) = http_client()
            .get_json::<Vec<participant::Model>>(&url, None)
            .await
        else {
            continue;
        };
        let base = catalog
            .into_iter()
            .find(|participant| participant.participant_id == participant_id)
            .and_then(|participant| {
                participant.extra_fields["dsp"]["base"]
                    .as_str()
                    .map(str::to_string)
            });
        if base.is_some() {
            return base;
        }
    }
    None
}
