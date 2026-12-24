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

use connector_api::MAX_POLICY_CACHE_TTL_SECS;
use serde::{Deserialize, Serialize};
use ymir_core::config::editable::EditableTrait;
use ymir_core::errors::{BadFormat, Errors, Outcome};

/// The `proxy` section: how the data proxy reaches back-ends and retries. Editable at runtime.
#[derive(Deserialize, Serialize, Clone, Debug)]
#[serde(default)]
pub struct ProxyConfig {
    /// Retries tolerated on infinite transfers before signalling a failure.
    pub max_retries: u32,
    /// L1 TTL of compiled policy groups and peer credentials in the PEP; `0` disables it.
    pub policy_cache_ttl_secs: u64,
    /// Accepts invalid or self-signed upstream certificates; development only.
    pub accept_invalid_certs: bool,
    /// Lets the proxy reach loopback and private addresses; development and local Docker only.
    pub allow_private_egress: bool,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            max_retries: 3,
            policy_cache_ttl_secs: 10,
            accept_invalid_certs: false,
            allow_private_egress: false,
        }
    }
}

impl EditableTrait for ProxyConfig {
    fn validate(&self) -> Outcome<()> {
        if self.policy_cache_ttl_secs > MAX_POLICY_CACHE_TTL_SECS {
            return Err(Errors::format(
                BadFormat::Received,
                format!("policy_cache_ttl_secs cannot exceed {MAX_POLICY_CACHE_TTL_SECS}"),
            ));
        }
        Ok(())
    }
}
