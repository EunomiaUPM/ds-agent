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

//! Discovery of a peer's DSP endpoint.

#[allow(clippy::module_inception)]
pub mod rpc;

use serde::{Deserialize, Serialize};
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

use crate::dsp_common::well_known_types::{DSPProtocolVersions, VersionPath, VersionResponse};

/// Version used to pick a peer's endpoint.
pub const DSP_CURRENT_VERSION: DSPProtocolVersions = DSPProtocolVersions::V2025_1;

/// Peer to look up in the connector's participant registry.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct WellKnownRPCRequest {
    pub participant_id: String,
}

/// Reading a peer's version document.
#[async_trait::async_trait]
pub trait WellKnownRPCTrait: Send + Sync {
    /// The peer's version document and its base URL, scoped to `user`'s visible participants.
    async fn fetch_dataspace_well_known_as(
        &self,
        user: &UserInfo,
        input: &WellKnownRPCRequest,
    ) -> Outcome<(VersionResponse, String)>;

    /// The peer's base URL for the current DSP version, scoped to `user`'s visible participants.
    async fn fetch_dataspace_current_path_as(
        &self,
        user: &UserInfo,
        input: &WellKnownRPCRequest,
    ) -> Outcome<VersionPath>;

    /// System-scoped lookup for internal DSP protocol callers.
    async fn fetch_dataspace_well_known(
        &self,
        input: &WellKnownRPCRequest,
    ) -> Outcome<(VersionResponse, String)> {
        self.fetch_dataspace_well_known_as(&UserInfo::system(), input)
            .await
    }

    /// System-scoped current-path lookup for internal DSP protocol callers.
    async fn fetch_dataspace_current_path(
        &self,
        input: &WellKnownRPCRequest,
    ) -> Outcome<VersionPath> {
        self.fetch_dataspace_current_path_as(&UserInfo::system(), input)
            .await
    }
}
