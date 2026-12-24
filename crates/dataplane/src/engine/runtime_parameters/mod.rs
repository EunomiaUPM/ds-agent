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

//! The placeholders of a connector instance filled at each transfer: from the subscribe response,
//! the keystore and the ingress URL.

mod jq;
mod keystore_lookup;
mod resolver;

use std::sync::OnceLock;

use regex::Regex;

pub use keystore_lookup::KeystoreLookup;
pub use resolver::RuntimeParametersResolver;

/// The `{{__RUNTIME_*__}}` placeholders, each capturing what it asks for.
pub struct RuntimePlaceholders;

impl RuntimePlaceholders {
    /// `{{__RUNTIME_JSON_{subscribe.data.ID}__}}`: a jq path.
    pub fn json() -> &'static Regex {
        static REGEX: OnceLock<Regex> = OnceLock::new();
        REGEX.get_or_init(|| {
            Regex::new(r"\{\{\s*__RUNTIME_JSON_\{(.+?)}__\s*}}")
                .expect("Invalid RUNTIME_JSON regex")
        })
    }

    /// `{{__RUNTIME_PARAMETER_{/key}__}}`: a parameter of the keystore.
    pub fn parameter() -> &'static Regex {
        static REGEX: OnceLock<Regex> = OnceLock::new();
        REGEX.get_or_init(|| {
            Regex::new(r"\{\{\s*__RUNTIME_PARAMETER_\{([^}]+)}__\s*\}\}")
                .expect("Invalid RUNTIME_PARAMETER regex")
        })
    }

    /// `{{__RUNTIME_SECRET_{/key}__}}`: a secret of the keystore.
    pub fn secret() -> &'static Regex {
        static REGEX: OnceLock<Regex> = OnceLock::new();
        REGEX.get_or_init(|| {
            Regex::new(r"\{\{\s*__RUNTIME_SECRET_\{([^}]+)}__\s*\}\}")
                .expect("Invalid RUNTIME_SECRET regex")
        })
    }
}
