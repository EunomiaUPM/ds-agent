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

//! Reads the secrets of a connector.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use connector_api::{SecretSource, SecretString};
use ymir_core::errors::{Errors, Outcome};

pub trait SecretValue {
    /// The secret as text, decoded when it is written in Base64.
    fn resolve(&self) -> Outcome<String>;
}

impl SecretValue for SecretString {
    fn resolve(&self) -> Outcome<String> {
        match &self.source {
            SecretSource::Plain(value) => Ok(value.clone()),
            SecretSource::Base64(encoded) => {
                let bytes = STANDARD
                    .decode(encoded)
                    .map_err(|e| Errors::parse("Failed to decode Base64 secret").with_source(e))?;
                String::from_utf8(bytes)
                    .map_err(|e| Errors::parse("Base64 secret is not valid UTF-8").with_source(e))
            }
        }
    }
}
