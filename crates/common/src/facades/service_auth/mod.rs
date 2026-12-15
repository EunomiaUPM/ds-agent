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

//! The deployment's service token: remote facades send it so guarded routes see the system user.

use std::sync::OnceLock;

use axum::http::HeaderMap;
use ymir_core::utils::bearer_headers;

/// Shared secret the services of one deployment use to call each other.
pub struct ServiceAuth;

impl ServiceAuth {
    /// Environment variable holding the secret (32+ characters); unset in a monolith.
    pub const ENV: &'static str = "EUNOMIA_SERVICE_TOKEN";

    /// The secret, read once from [`Self::ENV`]; `None` when unset or blank.
    pub fn secret() -> Option<&'static str> {
        static SECRET: OnceLock<Option<String>> = OnceLock::new();
        SECRET
            .get_or_init(|| Self::parse(std::env::var(Self::ENV).ok()))
            .as_deref()
    }

    /// Bearer headers with the secret, or `None` when the deployment has none.
    pub fn headers() -> Option<HeaderMap> {
        Self::secret().and_then(|s| bearer_headers(s).ok())
    }

    fn parse(raw: Option<String>) -> Option<String> {
        raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }
}

#[cfg(test)]
mod tests;
