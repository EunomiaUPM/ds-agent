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

//! What can change at runtime in the monolith ([`AgentLive`]), installed once per process.

use std::sync::{Arc, OnceLock};

use arc_swap::ArcSwap;
use serde::{Deserialize, Serialize};
use ymir_config::live::Live;
use ymir_config::traits::VerifyReqConfigTrait;
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_vc::VcRequirement;

use crate::config::services::traits::TransferConfigTrait;
use crate::config::types::traits::{EntityClientTrait, GaiaConfigTrait};
use crate::config::types::LegalPersonInfo;
use crate::config::ApplicationConfig;

/// The monolith's runtime config; the rest of [`ApplicationConfig`] needs a restart.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AgentLive {
    /// Credentials asked to peers (`ssi_auth.verify_req_config.vcs_requested`).
    pub vcs_requested: Vec<VcRequirement>,
    /// Class this participant claims as a GNAP client (`ssi_auth.client_config.class_id`).
    pub class_id: String,
    /// Gaia-X legal person (`ssi_auth.gaia_config.legal_person`); `None` without Gaia-X.
    pub legal_person: Option<LegalPersonInfo>,
    /// Default retries of the dataplane proxy (`transfer.proxy_max_retries`).
    pub proxy_max_retries: u32,
    /// Default L1 policy cache TTL in seconds for the dataplane PEP (`transfer.policy_cache_ttl_secs`).
    #[serde(default = "AgentLive::default_policy_cache_ttl_secs")]
    pub policy_cache_ttl_secs: u64,
}

static LIVE: OnceLock<ArcSwap<AgentLive>> = OnceLock::new();

impl AgentLive {
    /// Fallback L1 PEP cache TTL when deserializing pre-existing saved live configs.
    pub const DEFAULT_POLICY_CACHE_TTL_SECS: u64 = 10;
    /// Upper bound for `policy_cache_ttl_secs` (`3600` seconds = 1 hour).
    pub const MAX_POLICY_CACHE_TTL_SECS: u64 = 3_600;

    const fn default_policy_cache_ttl_secs() -> u64 {
        Self::DEFAULT_POLICY_CACHE_TTL_SECS
    }

    /// The values of the config file.
    pub fn from_config(config: &ApplicationConfig) -> Outcome<Self> {
        let ssi = config.ssi_auth()?;
        Ok(Self {
            vcs_requested: ssi.get_requested_vcs().to_vec(),
            class_id: ssi.client_config().class_id.clone(),
            legal_person: ssi.gaia_config().map(|g| g.legal_person.clone()),
            proxy_max_retries: config
                .transfer()
                .map(|t| t.proxy_max_retries())
                .unwrap_or(0),
            policy_cache_ttl_secs: config
                .transfer()
                .map(|t| t.policy_cache_ttl_secs())
                .unwrap_or(Self::DEFAULT_POLICY_CACHE_TTL_SECS),
        })
    }

    pub fn validate(&self) -> Outcome<()> {
        let bad = |why: &str| Err(Errors::format(BadFormat::Received, why.to_string()));
        if self.class_id.trim().is_empty() {
            return bad("class_id cannot be empty");
        }
        if self.policy_cache_ttl_secs > Self::MAX_POLICY_CACHE_TTL_SECS {
            return bad("policy_cache_ttl_secs cannot exceed 3600");
        }
        if let Some(lp) = &self.legal_person {
            if lp.name.trim().is_empty() {
                return bad("legal_person.name cannot be empty");
            }
            for address in [&lp.legal_address, &lp.headquarters_address] {
                if address.country_code.trim().is_empty() {
                    return bad("legal_person addresses need a country_code");
                }
            }
        }
        Ok(())
    }

    /// Installs or refreshes the process-wide live handle (supports simulated restarts in tests).
    pub fn install(value: AgentLive) -> Live<AgentLive> {
        match LIVE.get() {
            Some(cell) => {
                cell.store(Arc::new(value));
                Live::from_static(cell)
            }
            None => Live::from_static(LIVE.get_or_init(|| ArcSwap::from_pointee(value))),
        }
    }

    /// The installed one: `None` in tests and outside the monolith.
    pub fn installed() -> Option<Live<AgentLive>> {
        LIVE.get().map(Live::from_static)
    }

    /// Snapshot of the installed one, if any.
    pub fn current() -> Option<Arc<AgentLive>> {
        Self::installed().map(|live| live.load())
    }
}
