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
use ymir_core::secret::Secret;

/// `catalog.federated_catalog`: the Federated Catalog (EDC) whose cache the catalog agent reads.
///
/// The catalog agent asks its Management API (`POST {url}/v4/catalogs/request`) with `api_key` in
/// `x-api-key`; the key never reaches the console.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct FederatedCatalogConfig {
    /// Base of the Management API, e.g. `http://127.0.0.1:8181/api/management`.
    pub url: String,
    pub api_key: Secret<String>,
}

impl FederatedCatalogConfig {
    /// The query endpoint over the cached catalogs.
    pub fn catalogs_request_url(&self) -> String {
        format!("{}/v4/catalogs/request", self.url.trim_end_matches('/'))
    }
}
