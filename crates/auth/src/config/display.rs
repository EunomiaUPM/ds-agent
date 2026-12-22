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
use ymir_core::config::editable::{EditableTrait, InvalidSectionErrors};
use ymir_core::errors::{Errors, Outcome};
use ymir_gnap::grant_request::client::{Client, ClientDisplay, ClientKey, KeyProof};

/// The GNAP client class of this software (RFC 9635 §2.3): every ds-agent sends it.
pub const CLASS_ID: &str = "eunomia-ds-agent";

/// How this participant presents itself in its GNAP requests (`client.display`): `name`, the
/// company, is the nick its peers keep. Editable at runtime.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct DisplayConfig {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_uri: Option<String>,
}

impl DisplayConfig {
    /// GNAP client bound to `cert` (without its PEM armour) with HTTP signature proofs.
    pub fn gnap_client(&self, cert: &str) -> Client {
        let cert = cert
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .collect::<String>();
        Client {
            key: ClientKey::from_cert(KeyProof::HttpSig, cert),
            class_id: Some(CLASS_ID.to_string()),
            display: Some(ClientDisplay {
                name: self.name.clone(),
                uri: self.uri.clone(),
                logo_uri: self.logo_uri.clone(),
            }),
        }
    }
}

impl EditableTrait for DisplayConfig {
    fn validate(&self) -> Outcome<()> {
        if self.name.trim().is_empty() {
            return Err(Errors::invalid_section("display needs a name"));
        }
        Ok(())
    }
}
