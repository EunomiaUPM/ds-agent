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

/// The legal person of the Gaia-X self-attestation. Editable at runtime.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct LegalPersonInfo {
    pub legal_address: AddressInfo,
    pub headquarters_address: AddressInfo,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// A postal address; only the country is required.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct AddressInfo {
    pub country_code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub country_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub postal_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub street_address: Option<String>,
}

impl EditableTrait for LegalPersonInfo {
    fn validate(&self) -> Outcome<()> {
        let no_country = [&self.legal_address, &self.headquarters_address]
            .iter()
            .any(|address| address.country_code.trim().is_empty());
        if self.name.trim().is_empty() || no_country {
            return Err(Errors::invalid_section(
                "legal_person needs a name and the country_code of both addresses",
            ));
        }
        Ok(())
    }
}
