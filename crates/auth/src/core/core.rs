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

use super::AuthOrchestratorTrait;
use crate::data::factory::AuthRepoTrait;
use crate::modules::{
    GaiaSelfAttesterModule, GateKeeperModule, ParticipantModule, PeerConnectorModule,
    VcRequesterModule, VerifierModule,
};
use crate::services::callback::CallbackTrait;
use crate::services::gaia_self_attester::GaiaSelfAttesterTrait;
use crate::services::gatekeeper::{GateKeeperTrait, TokenAuthCache};
use crate::services::peer_connector::PeerConnectorTrait;
use crate::services::vc_requester::VcRequesterTrait;
use crate::services::{
    HasCallback, HasConfig, HasEventSink, HasGaiaSelfAttester, HasGateKeeper, HasPeerConnector,
    HasRepo, HasVcRequester,
};
use common::config::services::SsiAuthConfig;
use events::{EventSinkTrait, NoopEventSink};
use std::sync::Arc;
use ymir_core::errors::{Errors, Outcome};
use ymir_issuer::IssuerTrait;
use ymir_verifier::HasVerifier;
use ymir_verifier::VerifierTrait;
use ymir_wallet_client::{HasWallet, WalletModuleTrait, WalletTrait};

/// Every auth service of the agent wired together; implements all the capability modules.
pub struct AuthCore {
    vc_requester: Arc<dyn VcRequesterTrait>,
    peer_connector: Arc<dyn PeerConnectorTrait>,
    callback: Arc<dyn CallbackTrait>,
    gatekeeper: Arc<dyn GateKeeperTrait>,
    verifier: Arc<dyn VerifierTrait>,
    repo: Arc<dyn AuthRepoTrait>,
    wallet: Arc<dyn WalletTrait>,
    gaia: Option<Arc<dyn GaiaSelfAttesterTrait>>,
    issuer: Option<Arc<dyn IssuerTrait>>,
    config: Arc<SsiAuthConfig>,
    event_sink: Arc<dyn EventSinkTrait>,
    token_cache: TokenAuthCache,
}

impl AuthCore {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        vc_requester: Arc<dyn VcRequesterTrait>,
        peer_connector: Arc<dyn PeerConnectorTrait>,
        callback: Arc<dyn CallbackTrait>,
        gatekeeper: Arc<dyn GateKeeperTrait>,
        verifier: Arc<dyn VerifierTrait>,
        repo: Arc<dyn AuthRepoTrait>,
        wallet: Arc<dyn WalletTrait>,
        gaia: Option<Arc<dyn GaiaSelfAttesterTrait>>,
        issuer: Option<Arc<dyn IssuerTrait>>,
        config: Arc<SsiAuthConfig>,
        events: Option<Arc<dyn EventSinkTrait>>,
    ) -> AuthCore {
        AuthCore {
            vc_requester,
            peer_connector,
            callback,
            gatekeeper,
            verifier,
            repo,
            config,
            wallet,
            gaia,
            issuer,
            event_sink: events.unwrap_or_else(|| Arc::new(NoopEventSink)),
            token_cache: TokenAuthCache::default(),
        }
    }

    /// Whether the optional Gaia-X self-attester and local issuer are configured.
    pub fn has_gaia(&self) -> bool {
        self.gaia.is_some() && self.issuer.is_some()
    }
}

impl HasEventSink for AuthCore {
    fn event_sink(&self) -> Arc<dyn EventSinkTrait> {
        self.event_sink.clone()
    }
}

impl HasPeerConnector for AuthCore {
    fn peer_connector(&self) -> Arc<dyn PeerConnectorTrait> {
        self.peer_connector.clone()
    }
}

impl HasConfig for AuthCore {
    fn config(&self) -> Arc<SsiAuthConfig> {
        self.config.clone()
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

    fn token_cache(&self) -> Option<&TokenAuthCache> {
        Some(&self.token_cache)
    }
}

impl HasVerifier for AuthCore {
    fn verifier(&self) -> Arc<dyn VerifierTrait> {
        self.verifier.clone()
    }
}

impl HasGaiaSelfAttester for AuthCore {
    fn gaia(&self) -> Outcome<Arc<dyn GaiaSelfAttesterTrait>> {
        self.gaia
            .clone()
            .ok_or_else(|| Errors::not_impl("Gaia-X module is not configured", None))
    }

    fn try_issuer(&self) -> Outcome<Arc<dyn IssuerTrait>> {
        self.issuer
            .clone()
            .ok_or_else(|| Errors::not_impl("Gaia-X issuer module is not configured", None))
    }
}

impl PeerConnectorModule for AuthCore {}
impl ParticipantModule for AuthCore {}
impl VcRequesterModule for AuthCore {}

impl GaiaSelfAttesterModule for AuthCore {}
impl VerifierModule for AuthCore {}

impl GateKeeperModule for AuthCore {}
impl WalletModuleTrait for AuthCore {}

impl AuthOrchestratorTrait for AuthCore {}
