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
use ymir_config::traits::{DidConfigTrait, VerifyReqConfigTrait, WalletConfigTrait};
use ymir_config::types::{DidConfig, VerifyReqConfig, WalletConfig};
use ymir_core::errors::Outcome;

use crate::config::services::traits::SsiAuthConfigTrait;
use crate::config::types::traits::{
    EntityClientTrait, GaiaConfigTrait, GlobalConfigLoader, Oid4VpServiceTrait,
};
use crate::config::types::{EntityClientConfig, GaiaConfig, Oid4VpService};
use ymir_config::traits::{CommonConfigTrait, ConfigLoader};
use ymir_config::types::CommonConfig;

/// `ssi_auth` section: wallet, DID, verification and client settings of the auth agent.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SsiAuthConfig {
    common_config: CommonConfig,
    wallet_config: WalletConfig,
    client_config: EntityClientConfig,
    did_config: DidConfig,
    verify_req_config: VerifyReqConfig,
    oid4vp_service: Oid4VpService,
    gaia_config: Option<GaiaConfig>,
}

impl DidConfigTrait for SsiAuthConfig {
    fn did_config(&self) -> &DidConfig {
        &self.did_config
    }
}

impl VerifyReqConfigTrait for SsiAuthConfig {
    fn verify_req_config(&self) -> &VerifyReqConfig {
        &self.verify_req_config
    }
}

impl WalletConfigTrait for SsiAuthConfig {
    fn wallet_config(&self) -> &WalletConfig {
        &self.wallet_config
    }
}

impl ConfigLoader for SsiAuthConfig {
    fn load(env_file: &str) -> Outcome<Self> {
        Self::global_load(env_file)
            .and_then(|data| data.ssi_auth().cloned())
            .or_else(|_| Self::local_load(env_file))
    }
}

impl CommonConfigTrait for SsiAuthConfig {
    fn common(&self) -> &CommonConfig {
        &self.common_config
    }
}

impl EntityClientTrait for SsiAuthConfig {
    fn client_config(&self) -> &EntityClientConfig {
        &self.client_config
    }
}

impl GaiaConfigTrait for SsiAuthConfig {
    fn gaia_config(&self) -> Option<&GaiaConfig> {
        self.gaia_config.as_ref()
    }
}

impl Oid4VpServiceTrait for SsiAuthConfig {
    fn oid4vp_service(&self) -> &Oid4VpService {
        &self.oid4vp_service
    }
}

impl SsiAuthConfigTrait for SsiAuthConfig {
    fn is_gaia_active(&self) -> bool {
        self.gaia_config.is_some()
    }
}
