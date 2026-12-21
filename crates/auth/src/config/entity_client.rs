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
use ymir_gnap::grant_request::client::{Client, ClientKey, KeyProof};

/// How this participant presents itself in its GNAP requests. Editable at runtime.
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
pub struct EntityClientConfig {
    /// What the participant calls itself; the authority keeps it as its nick.
    pub class_id: String,
    /// Read but not sent yet.
    pub display: Option<DisplayInfo>,
}

/// Name and links shown to the authority.
#[derive(Deserialize, Serialize, Clone, Debug)]
pub struct DisplayInfo {
    pub name: String,
    pub uri: Option<String>,
    pub logo_uri: Option<String>,
}

impl EntityClientConfig {
    /// GNAP client bound to `cert` (without its PEM armour) with HTTP signature proofs.
    pub fn gnap_client(&self, cert: &str) -> Client {
        let cert = cert
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .collect::<String>();
        Client {
            key: ClientKey::from_cert(KeyProof::HttpSig, cert),
            class_id: Some(self.class_id.clone()),
            display: None,
        }
    }
}

impl EditableTrait for EntityClientConfig {
    fn validate(&self) -> Outcome<()> {
        if self.class_id.trim().is_empty() {
            return Err(Errors::invalid_section("client needs a class_id"));
        }
        Ok(())
    }
}
