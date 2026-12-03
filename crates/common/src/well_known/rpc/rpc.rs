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

use ymir_data::entities::shared::participant::Model as Mates;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::client::ClientExt;
use ymir_core::types::oauth::UserInfo;
use ymir_core::types::participants::ParticipantType;
use ymir_core::utils::http_client;

use crate::dsp_common::well_known_types::{VersionPath, VersionResponse};
use crate::facades::mates_facade::MatesFacadeTrait;
use crate::well_known::rpc::{WellKnownRPCRequest, WellKnownRPCTrait, DSP_CURRENT_VERSION};

/// Looks peers up in the participant registry and fetches their version documents.
pub struct WellKnownRPCService {
    mates_facade: Arc<dyn MatesFacadeTrait>,
}

impl WellKnownRPCService {
    pub fn new(mates_facade: Arc<dyn MatesFacadeTrait>) -> Self {
        Self { mates_facade }
    }
    /// Address of peer `mate_id`, read as the system user: any known peer.
    async fn get_base_url(&self, mate_id: &str) -> Outcome<String> {
        let participant = self
            .mates_facade
            .get_mate_by_id(&UserInfo::system(), mate_id.to_string())
            .await
            .map_err(|e| Errors::missing_resource(mate_id, "Mate not found", Some(Box::new(e))))?;
        Ok(participant.base_url)
    }
}

#[async_trait::async_trait]
impl WellKnownRPCTrait for WellKnownRPCService {
    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dsp-peer"))]
    async fn fetch_dataspace_well_known(
        &self,
        input: &WellKnownRPCRequest,
    ) -> Outcome<(VersionResponse, String)> {
        let mate_id = input.participant_id.clone();
        let base_url = self.get_base_url(&mate_id).await?;
        let url = format!("{base_url}/.well-known/dspace-version");
        let response = http_client()
            .get_json::<VersionResponse>(url.as_str(), None)
            .await?;
        Ok((response, base_url))
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(peer.service = "dsp-peer"))]
    async fn fetch_dataspace_current_path(
        &self,
        input: &WellKnownRPCRequest,
    ) -> Outcome<VersionPath> {
        let known = self
            .mates_facade
            .get_all_mates(&UserInfo::system())
            .await
            .unwrap_or_default();
        if let Some(path) = federated_dsp_base(&known, &input.participant_id).await {
            return Ok(VersionPath { path });
        }
        let (wk, base_url) = self.fetch_dataspace_well_known(input).await?;

        let current = wk
            .protocol_versions
            .iter()
            .find(|p| p.version == DSP_CURRENT_VERSION);
        if current.is_none() {
            return Err(Errors::parse("Could not find protocol version", None));
        }
        let current = current.unwrap();
        let path = format!("{}{}", base_url, current.path);
        Ok(VersionPath { path })
    }
}

/// DSP base of `participant_id` as the authorities among `known` publish it in their federated catalog.
pub async fn federated_dsp_base(known: &[Mates], participant_id: &str) -> Option<String> {
    for authority in known.iter().filter(|m| m.participant_type == ParticipantType::Authority) {
        let url = format!("{}/.well-known/federated-catalog", authority.base_url.trim_end_matches('/'));
        let Ok(catalog) = http_client().get_json::<Vec<Mates>>(&url, None).await else {
            continue;
        };
        let base = catalog
            .into_iter()
            .find(|participant| participant.participant_id == participant_id)
            .and_then(|participant| participant.extra_fields["dsp"]["base"].as_str().map(str::to_string));
        if base.is_some() {
            return base;
        }
    }
    None
}
