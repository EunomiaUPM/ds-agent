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

//! `AuthCore`: every auth service wired together, implementing every capability module.

use std::sync::Arc;

use ymir_core::config::address::ApiAddress;
use ymir_core::errors::{Errors, Outcome};
use ymir_verifier::HasVerifier;
use ymir_verifier::VerifierTrait;
use ymir_wallet_client::{HasWallet, WalletModuleTrait, WalletTrait};

use crate::data::AuthRepoTrait;
use crate::modules::{
    DatasetRegistryModule, GaiaSelfAttesterModule, GateKeeperModule, GateTokenModule,
    ParticipantModule, ParticipantRecordModule, PeerConnectorModule, PeerTokenModule,
    VcRequesterModule, VerifierModule,
};
use crate::services::callback::CallbackTrait;
use crate::services::events::AuthEventsTrait;
use crate::services::gaia_self_attester::GaiaServicesTrait;
use crate::services::gate_token::{cache::TokenCacheTrait, GateTokenTrait};
use crate::services::gatekeeper::GateKeeperTrait;
use crate::services::peer_connector::PeerConnectorTrait;
use crate::services::vc_requester::VcRequesterTrait;
use crate::services::{
    HasAddress, HasCallback, HasEvents, HasGaia, HasGateKeeper, HasGateToken, HasPeerConnector,
    HasRepo, HasVcRequester,
};

/// Every auth service of the agent wired together; implements all the capability modules.
pub struct AuthCore {
    pub vc_requester: Arc<dyn VcRequesterTrait>,
    pub peer_connector: Arc<dyn PeerConnectorTrait>,
    pub callback: Arc<dyn CallbackTrait>,
    pub gatekeeper: Arc<dyn GateKeeperTrait>,
    pub gate_token: Arc<dyn GateTokenTrait>,
    pub verifier: Arc<dyn VerifierTrait>,
    pub repo: Arc<dyn AuthRepoTrait>,
    pub wallet: Arc<dyn WalletTrait>,
    /// With the legal person only.
    pub gaia: Option<Arc<dyn GaiaServicesTrait>>,
    pub address: ApiAddress,
    pub events: Arc<dyn AuthEventsTrait>,
    pub token_cache: Arc<dyn TokenCacheTrait>,
}

impl AuthCore {
    /// Whether Gaia-X self-attestation and its issuer are configured.
    pub fn has_gaia(&self) -> bool {
        self.gaia.is_some()
    }
}

impl HasEvents for AuthCore {
    fn events(&self) -> Arc<dyn AuthEventsTrait> {
        self.events.clone()
    }
}

impl HasPeerConnector for AuthCore {
    fn peer_connector(&self) -> Arc<dyn PeerConnectorTrait> {
        self.peer_connector.clone()
    }
}

impl HasAddress for AuthCore {
    fn address(&self) -> &ApiAddress {
        &self.address
    }
}

impl HasRepo for AuthCore {
    fn repo(&self) -> Arc<dyn AuthRepoTrait> {
        self.repo.clone()
    }
}

impl HasCallback for AuthCore {
    fn callback(&self) -> Arc<dyn CallbackTrait> {
        self.callback.clone()
    }
}

impl HasWallet for AuthCore {
    fn wallet(&self) -> Arc<dyn WalletTrait> {
        self.wallet.clone()
    }
}

impl HasVcRequester for AuthCore {
    fn vc_requester(&self) -> Arc<dyn VcRequesterTrait> {
        self.vc_requester.clone()
    }
}

impl HasGateKeeper for AuthCore {
    fn gatekeeper(&self) -> Arc<dyn GateKeeperTrait> {
        self.gatekeeper.clone()
    }
}

impl HasGateToken for AuthCore {
    fn gate_token(&self) -> Arc<dyn GateTokenTrait> {
        self.gate_token.clone()
    }

    fn token_cache(&self) -> Arc<dyn TokenCacheTrait> {
        self.token_cache.clone()
    }
}

impl HasVerifier for AuthCore {
    fn verifier(&self) -> Arc<dyn VerifierTrait> {
        self.verifier.clone()
    }
}

impl HasGaia for AuthCore {
    fn gaia(&self) -> Outcome<Arc<dyn GaiaServicesTrait>> {
        self.gaia
            .clone()
            .ok_or_else(|| Errors::not_impl("Gaia-X module is not configured"))
    }
}

impl PeerConnectorModule for AuthCore {}
impl PeerTokenModule for AuthCore {}
impl ParticipantModule for AuthCore {}
impl ParticipantRecordModule for AuthCore {}
impl VcRequesterModule for AuthCore {}

impl GaiaSelfAttesterModule for AuthCore {}
impl VerifierModule for AuthCore {}

impl GateKeeperModule for AuthCore {}
impl GateTokenModule for AuthCore {}
impl DatasetRegistryModule for AuthCore {}
impl WalletModuleTrait for AuthCore {}
