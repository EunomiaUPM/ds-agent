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
use serde_json::Value;
use ymir_gnap::grant_request::access::ResourceAccess;

/// The federated catalog and the accesses to ask it for.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FederationView {
    /// Base URL, the one to connect to.
    pub url: String,
    pub did: String,
    pub name: String,
    /// The catalog's GNAP grant endpoint.
    pub access_url: String,
    pub read_url: String,
    pub registry_url: String,
    /// What to ask for to enrol (G1).
    pub enrollment_access: Vec<ResourceAccess>,
    /// What to ask for to read the catalog (G3).
    pub read_access: Vec<ResourceAccess>,
}

/// What the federated catalog answers to a reader.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FederatedCatalogView {
    pub catalog: FederatedCatalogRef,
    pub participants: Vec<FederatedParticipantView>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FederatedCatalogRef {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
}

/// An enrolled participant and the copy of its catalog crawled by the federated catalog.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FederatedParticipantView {
    pub participant_id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub dsp_url: Option<String>,
    #[serde(default)]
    pub enrolled_at: Option<String>,
    pub crawl: CrawlView,
    /// Absent until crawled, or when the participant refused the crawl grant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<Value>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CrawlView {
    pub state: CrawlState,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub crawled_at: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CrawlState {
    Ok,
    Failed,
    Pending,
    /// The participant has not granted the crawl.
    NoAccess,
}
