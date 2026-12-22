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

use serde::{Deserialize, Serialize};
use ymir_core::types::Live;
use ymir_oid4vc::verification::RequestPassing;
use ymir_verifier::RequestedVcs;
use ymir_wallet_client::config::{DidConfig, WalletConfig};
use ymir_wallet_client::services::fafnir::FafnirConfig;

use super::{DisplayConfig, LegalPersonInfo};

/// The `auth` section: wallet, identity towards peers and what it asks of them. The `Live` parts can
/// change while it runs.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct AuthConfig {
    wallet: WalletConfig,
    did: DidConfig,
    /// How it presents itself to its peers; `class_id` is fixed ([`super::CLASS_ID`]).
    display: Live<DisplayConfig>,
    /// How the presentation requests reach the peer's wallet.
    request_passing: RequestPassing,
    requested_vcs: Live<RequestedVcs>,
    /// With it, the Gaia-X self-attester and the local issuer; decided at start.
    legal_person: Option<Live<LegalPersonInfo>>,
}

impl AuthConfig {
    pub fn fafnir(&self) -> FafnirConfig {
        FafnirConfig::new(self.wallet.clone(), self.did.clone())
    }
    pub fn display(&self) -> &Live<DisplayConfig> {
        &self.display
    }
    pub fn request_passing(&self) -> RequestPassing {
        self.request_passing
    }
    /// The credentials asked to peers.
    pub fn requested_vcs(&self) -> &Live<RequestedVcs> {
        &self.requested_vcs
    }
    pub fn legal_person(&self) -> Option<&Live<LegalPersonInfo>> {
        self.legal_person.as_ref()
    }
}
