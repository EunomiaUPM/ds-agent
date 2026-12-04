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

//! SSI auth agent as a composable module: wallet, GNAP gatekeeper, verifier and issuer.

use std::sync::Arc;

use crate::core::AuthCore;
use crate::data::migrations::get_auth_migrations;
use crate::data::sea_orm::factory::AuthRepoForSql;
use crate::facades::{GrantsLocalFacade, MatesLocalFacade, RegistryLocalFacade};
use crate::http::AuthRouter;
use crate::services::callback::BasicCallbackService;
use crate::services::gaia_self_attester::{GaiaSelfAttester, GaiaSelfAttesterTrait};
use crate::services::gatekeeper::gnap::{GnapGateKeeperConfig, GnapGateKeeperService};
use crate::services::peer_connector::gnap::{GnapPeerConnectorConfig, GnapPeerConnectorService};
use crate::services::vc_requester::basic::{VCReqService, VCRequesterConfig};
use crate::setup::seeders::SelfParticipantOnboarder;
use crate::workers::GrantExpiryWorker;
use crate::SERVICE_NAME;
use axum::Router;
use ymir_module_loader::workers::BackgroundWorker;
use common::config::services::SsiAuthConfig;
use common::config::types::traits::{GaiaConfigTrait, Oid4VpServiceTrait};
use ymir_config::traits::CommonConfigTrait;
use common::config::live::AgentLive;
use common::config::types::Oid4VpService;
use common::facades::AuthPorts;
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::service_module::ServiceModuleTrait;
use common::routes::auth::gate;
use events::EventSinkTrait;
use sea_orm_migration::MigrationTrait;
use ymir_config::traits::{ApiConfigTrait, HostsConfigTrait, WalletConfigTrait};
use ymir_config::types::{EventNodeIdentity, HostType};
use ymir_core::errors::{Errors, Outcome};
use ymir_issuer::{IssuerTrait, oid4vci_1_0};
use ymir_oauth::token_validator::OauthTokenValidatorTrait;
use ymir_vault::VaultService;
use ymir_verifier::{VerifierTrait, oid4vp_1_0, oid4vp_draft20};
use ymir_wallet_client::fafnir::{FafnirConfig, FafnirService};
use ymir_wallet_client::{HasWallet, WalletTrait};
use ymir_crypto::dids::{DidService, DidServiceType};
use ymir_wallet_client::types::WalletInstance;

/// SSI auth agent as a module: wallet, gatekeeper, verifier and, optionally, issuer and Gaia-X.
pub struct AuthModule {
    core: Arc<AuthCore>,
    /// The process-wide validator from the root context, for the OAuth guard of the user routes.
    oauth_token_validator: Arc<dyn OauthTokenValidatorTrait>,
    /// Node identity enriched once the local participant DID is resolved.
    node_identity: Arc<EventNodeIdentity>,
}

impl AuthModule {
    /// Builds the auth core on the shared root context: connects to the configured wallet, wires
    /// every service and takes the token validator from the root. Fails if the wallet cannot be
    /// reached or is not supported.
    pub async fn compose(
        config: &SsiAuthConfig,
        root: &RootContext,
        events: Arc<dyn EventSinkTrait>,
    ) -> Outcome<Self> {
        // ===== CONFIG ============================================================================
        let vault = root.vault.clone();
        let db_connection = root.db.clone();
        let mut vc_req_config = VCRequesterConfig::from(config);
        let mut peer_connector_config = GnapPeerConnectorConfig::from(config);
        let mut gatekeeper_config = GnapGateKeeperConfig::from(config);
        // The runtime config, when the process installed one (the monolith does).
        let live = AgentLive::installed();
        if let Some(live) = live {
            vc_req_config = vc_req_config.with_live_class_id(live.view(|l| l.class_id.clone()));
            peer_connector_config =
                peer_connector_config.with_live_class_id(live.view(|l| l.class_id.clone()));
            gatekeeper_config = gatekeeper_config.with_live_vcs(live.view(|l| l.vcs_requested.clone()));
        }
        let core_config = Arc::new(config.clone());

        // ===== WALLET ============================================================================
        let wallet = Self::wallet(config, vault.clone()).await?;
        let arc_identity = wallet.get_identity();

        // ===== SERVICES ==========================================================================
        let vc_requester = Arc::new(VCReqService::new(vault.clone(), vc_req_config));
        let peer_connector = Arc::new(GnapPeerConnectorService::new(
            vault.clone(),
            peer_connector_config,
        ));
        let callback = Arc::new(BasicCallbackService::new(vault.clone()));
        let repo = Arc::new(AuthRepoForSql::create_repo(db_connection));
        let gatekeeper = Arc::new(GnapGateKeeperService::new(gatekeeper_config));
        let verifier: Arc<dyn VerifierTrait> = match config.oid4vp_service() {
            Oid4VpService::Draft20 => {
                let config = oid4vp_draft20::VerifierConfig::from(config);
                Arc::new(oid4vp_draft20::VerifierService::new(config))
            }
            Oid4VpService::V1_0 => {
                let config = oid4vp_1_0::VerifierConfig::from(config);
                Arc::new(oid4vp_1_0::VerifierService::new(
                    config,
                    vault.clone(),
                    arc_identity.clone(),
                ))
            }
        };

        // ===== OPTIONAL: GAIA-X SELF-ATTESTATION AND ISSUER ======================================
        let (gaia, issuer) = match config.gaia_config() {
            Some(gaia_config) => {
                let issuer_config = oid4vci_1_0::IssuerConfig::from(config);

                let mut attester = GaiaSelfAttester::new(gaia_config.clone(), arc_identity.clone());
                if let Some(live) = live {
                    attester = attester.with_live_legal_person(live.view(|l| l.legal_person.clone()));
                }
                let gaia: Arc<dyn GaiaSelfAttesterTrait> = Arc::new(attester);

                let issuer: Arc<dyn IssuerTrait> = Arc::new(oid4vci_1_0::IssuerService::new(
                    issuer_config,
                    vault.clone(),
                    arc_identity.clone(),
                ));

                (Some(gaia), Some(issuer))
            }
            None => (None, None),
        };

        // ===== CORE ==============================================================================
        let core = Arc::new(AuthCore::new(
            vc_requester,
            peer_connector,
            callback,
            gatekeeper,
            verifier,
            repo,
            wallet,
            gaia,
            issuer,
            core_config,
            Some(events),
        ));

        // ===== MODULE ============================================================================
        Ok(Self {
            core,
            oauth_token_validator: root.validator.clone(),
            node_identity: root.node_identity.clone(),
        })
    }

    /// The configured wallet, advertising this agent's GNAP gate as the authorization server of
    /// its DID. Fails for WaltId, a legacy option, or if Fafnir cannot be reached.
    async fn wallet(
        config: &SsiAuthConfig,
        vault: Arc<VaultService>,
    ) -> Outcome<Arc<dyn WalletTrait>> {
        // Peers append `gate::ACCESS` (and `gate::CONTINUE`) to the advertised gate.
        let services = vec![DidService::basic(
            DidServiceType::AuthorizationServer,
            format!(
                "{}{}{}",
                config.common().get_host(HostType::Http),
                config.common().get_api_version(),
                gate::PREFIX
            ),
        )];

        match config.get_wallet() {
            WalletInstance::WaltId => Err(Errors::not_impl("WaltId is a legacy option", None)),
            WalletInstance::Fafnir => {
                let fafnir_config = FafnirConfig::from(config);
                let wallet = FafnirService::new(fafnir_config, vault.clone(), services).await?;
                Ok(Arc::new(wallet))
            }
        }
    }

    /// Onboards this agent's own wallet as a participant; registered by the monolith only.
    /// This agent's wallet, e.g. to rebind its identity when the certificate changes.
    pub fn wallet_handle(&self) -> Arc<dyn WalletTrait> {
        self.core.wallet()
    }

    pub fn self_participant_onboarder(&self) -> SelfParticipantOnboarder {
        SelfParticipantOnboarder::new(self.core.clone(), self.node_identity.clone())
    }

    /// Auth ports served in-process, for every agent sharing this process.
    pub fn local_ports(&self) -> AuthPorts {
        AuthPorts {
            mates: Arc::new(MatesLocalFacade::new(self.core.clone())),
            grants: Arc::new(GrantsLocalFacade::new(
                self.core.clone(),
                self.core.clone(),
            )),
            registry: Arc::new(RegistryLocalFacade::new(self.core.clone())),
        }
    }

    /// Static, so the hosting agent's migrator can list them.
    pub fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        get_auth_migrations()
    }
}

impl ServiceModuleTrait for AuthModule {
    fn name(&self) -> &'static str {
        SERVICE_NAME
    }

    fn migrations(&self) -> Vec<Box<dyn MigrationTrait>> {
        Self::migrations()
    }

    fn http(&self) -> Option<(String, Router)> {
        let r = AuthRouter::new(self.core.clone(), self.oauth_token_validator.clone());
        Some((String::new(), r.router()))
    }

    fn workers(&self) -> Vec<Box<dyn BackgroundWorker>> {
        vec![
            Box::new(GrantExpiryWorker::new(
                self.core.clone(),
                self.core.clone(),
            )),
        ]
    }
}
