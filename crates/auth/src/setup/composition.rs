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

//! Auth agent as a composable module: wallet, GNAP gatekeeper, verifier and issuer.

use std::sync::Arc;

use axum::Router;
use common_access::facades::auth::AuthPorts;
use common_dsp::routes::auth::gate;
use events::config::EventNodeIdentity;
use events::EventSinkTrait;
use sea_orm_migration::MigrationTrait;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress, Transport};
use ymir_core::config::editable::EditableTrait;
use ymir_core::errors::Outcome;
use ymir_crypto::dids::{DidService, DidServiceType};
use ymir_issuer::services::oid4vci::IssuerService;
use ymir_module_loader::{AgentModuleTrait, BackgroundWorker, RootContext};
use ymir_oauth::token_validator::OauthTokenValidatorTrait;
use ymir_verifier::services::oid4vp::{VerifierConfig, VerifierService};
use ymir_wallet_client::services::fafnir::FafnirService;
use ymir_wallet_client::{HasWallet, WalletTrait};

use super::AuthSeeder;
use crate::config::AuthConfig;
use crate::core::AuthCore;
use crate::data::{self, AuthRepoForSql};
use crate::facades::{GrantsLocalFacade, ParticipantsLocalFacade, RegistryLocalFacade};
use crate::http::AuthRouter;
use crate::services::callback::BasicCallbackService;
use crate::services::events::AuthEvents;
use crate::services::gaia_self_attester::{GaiaSelfAttester, GaiaServices, GaiaServicesTrait};
use crate::services::gate_token::{cache::TokenAuthCache, GnapTokenService};
use crate::services::gatekeeper::GnapGateKeeperService;
use crate::services::peer_connector::GnapPeerConnectorService;
use crate::services::vc_requester::VcRequesterService;
use crate::GrantExpiryWorker;
use crate::SERVICE_NAME;

/// Auth agent as a module: wallet, gatekeeper, verifier and, optionally, issuer and Gaia-X.
pub struct AuthModule {
    core: Arc<AuthCore>,
    /// The process-wide validator from the root context, for the OAuth guard of the user routes.
    oauth_token_validator: Arc<dyn OauthTokenValidatorTrait>,
    openapi: String,
}

impl AuthModule {
    /// Builds the auth core on the shared root context: connects to the wallet, wires every
    /// service and takes the token validator from the root. `class_id` is the software it presents
    /// itself as. Fails if the config is not valid or
    /// the wallet cannot be reached.
    pub async fn compose(
        address: &ApiAddress,
        class_id: &str,
        config: &AuthConfig,
        openapi: String,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
    ) -> Outcome<Self> {
        config.display().get().validate()?;
        if let Some(legal_person) = config.legal_person() {
            legal_person.get().validate()?;
        }
        let vault = root.vault.clone();

        // ===== WALLET ============================================================================
        let services = Self::did_services(address);
        let wallet = FafnirService::new(config.fafnir(), vault.clone(), services).await?;
        let identity = wallet.get_identity();
        let wallet: Arc<dyn WalletTrait> = Arc::new(wallet);

        // ===== SERVICES ==========================================================================
        let display = config.display().clone();
        let vc_requester = Arc::new(VcRequesterService::new(
            vault.clone(),
            address.clone(),
            class_id,
            display.clone(),
        ));
        let peer_connector = Arc::new(GnapPeerConnectorService::new(
            vault.clone(),
            address.clone(),
            class_id,
            display,
        ));
        let callback = Arc::new(BasicCallbackService::new(vault.clone()));
        let repo = Arc::new(AuthRepoForSql::new(root.db.clone()));
        let gatekeeper = Arc::new(GnapGateKeeperService::new(
            address.clone(),
            config.requested_vcs().clone(),
        ));
        let verifier = VerifierConfig::new(address.clone(), config.request_passing());
        let verifier = Arc::new(VerifierService::new(
            verifier,
            vault.clone(),
            identity.clone(),
        ));

        // ===== OPTIONAL: GAIA-X SELF-ATTESTATION AND ISSUER ======================================
        let gaia = config.legal_person().map(|legal_person| {
            let gaia: Arc<dyn GaiaServicesTrait> = Arc::new(GaiaServices::new(
                Arc::new(GaiaSelfAttester::new(
                    legal_person.clone(),
                    identity.clone(),
                )),
                Arc::new(IssuerService::new(address.clone(), vault.clone(), identity)),
            ));
            gaia
        });

        // ===== CORE ==============================================================================
        let core = Arc::new(AuthCore {
            vc_requester,
            peer_connector,
            callback,
            gatekeeper,
            gate_token: Arc::new(GnapTokenService::new(address.clone())),
            verifier,
            repo,
            wallet,
            gaia,
            address: address.clone(),
            events: Arc::new(AuthEvents::new(events)),
            token_cache: Arc::new(TokenAuthCache::default()),
        });

        Ok(Self {
            core,
            oauth_token_validator: root.validator.clone(),
            openapi,
        })
    }

    /// What its DID document says it offers: this agent's GNAP gate as its authorization server.
    /// Peers append `gate::ACCESS` (and `gate::CONTINUE`) to it.
    fn did_services(address: &ApiAddress) -> Vec<DidService> {
        vec![DidService::basic(
            DidServiceType::AuthorizationServer,
            format!("{}{}", address.base_url(Transport::Http), gate::PREFIX),
        )]
    }

    /// This agent's wallet, e.g. to rebind its identity when the certificate changes.
    pub fn wallet_handle(&self) -> Arc<dyn WalletTrait> {
        self.core.wallet()
    }

    /// Onboards this agent's own wallet as a participant; registered by the monolith only.
    pub fn seeder(&self, node_identity: Arc<EventNodeIdentity>) -> AuthSeeder {
        AuthSeeder::new(self.core.clone(), node_identity)
    }

    /// Auth ports served in-process, for every agent sharing this process.
    pub fn local_ports(&self) -> AuthPorts {
        AuthPorts {
            participants: Arc::new(ParticipantsLocalFacade::new(self.core.clone())),
            grants: Arc::new(GrantsLocalFacade::new(self.core.clone(), self.core.clone())),
            registry: Arc::new(RegistryLocalFacade::new(self.core.clone())),
        }
    }

    /// Static, so the hosting agent's migrator can list them.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        data::migrations()
    }
}

impl AgentModuleTrait for AuthModule {
    fn name(&self) -> &'static str {
        SERVICE_NAME
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn http(&self) -> Option<(String, Router)> {
        let router = AuthRouter::new(
            self.core.clone(),
            self.oauth_token_validator.clone(),
            self.openapi.clone(),
        );
        Some((String::new(), router.router()))
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        vec![Box::new(GrantExpiryWorker::new(
            self.core.clone(),
            self.core.clone(),
        ))]
    }
}
