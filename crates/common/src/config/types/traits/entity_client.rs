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

use crate::config::types::{DisplayInfo, EntityClientConfig};
use ymir_core::errors::Outcome;
use ymir_gnap::grant_request::client::{Client, ClientKey, KeyProof};

/// Access to the client identity this participant uses with the authority.
pub trait EntityClientTrait {
    fn client_config(&self) -> &EntityClientConfig;
    /// Class this participant claims, such as `Provider`; owned, so it may come from the runtime
    /// config.
    // fn get_clas_id(&self) -> &str {
    //     &self.client_config().class_id
    // }
    fn get_clas_id(&self) -> String {
        self.client_config().class_id.clone()
    }
    fn get_display_info(&self) -> Option<&DisplayInfo> {
        self.client_config().display.as_ref()
    }
    /// GNAP client bound to `cert` (PEM armour is stripped) with HTTP signature proofs.
    fn get_client(&self, cert: &str) -> Outcome<Client> {
        let clean_cert = cert
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .collect::<String>();

        Ok(Client {
            key: ClientKey::cert(KeyProof::HttpSig, clean_cert),
            class_id: Some(self.get_clas_id()),
            display: None,
        })
    }
}
