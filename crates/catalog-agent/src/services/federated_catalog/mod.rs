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

//! The catalogs the configured Federated Catalog crawled from the dataspace's participants.

pub mod service;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ymir_core::errors::Outcome;

/// A participant's catalog as the Federated Catalog cached it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FederatedCatalogEntry {
    /// The DID the catalog names as its participant.
    pub participant_id: String,
    /// The DSP endpoint it was crawled from (`edc:originator`).
    pub dsp_url: Option<String>,
    /// The DSP catalog, compact JSON-LD as the Federated Catalog keeps it.
    pub catalog: Value,
}

/// What `GET /federated-catalog` answers: whether a Federated Catalog is configured and who it
/// crawled. The catalogs stay behind the grants: a user reads one live, with access to it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FederatedCatalogView {
    pub configured: bool,
    pub participants: Vec<FederatedParticipantView>,
}

/// A participant the Federated Catalog crawled, without its catalog.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FederatedParticipantView {
    pub participant_id: String,
    /// The DSP endpoint it was crawled from (`edc:originator`).
    pub dsp_url: Option<String>,
}

impl From<FederatedCatalogEntry> for FederatedParticipantView {
    fn from(entry: FederatedCatalogEntry) -> Self {
        Self {
            participant_id: entry.participant_id,
            dsp_url: entry.dsp_url,
        }
    }
}

impl FederatedCatalogEntry {
    const PARTICIPANT_ID: [&'static str; 3] = [
        "participantId",
        "dspace:participantId",
        "https://w3id.org/dspace/2025/1/participantId",
    ];
    const ORIGINATOR: [&'static str; 3] = [
        "edc:originator",
        "originator",
        "https://w3id.org/edc/v0.0.1/ns/originator",
    ];

    /// One entry per participant, in the order the catalogs came; a catalog naming no participant
    /// is left out and a second one of the same participant keeps the first.
    pub fn from_catalogs(catalogs: Vec<Value>) -> Vec<Self> {
        let mut entries: Vec<Self> = Vec::new();
        for catalog in catalogs {
            let Some(participant_id) = Self::first_text(&catalog, &Self::PARTICIPANT_ID) else {
                continue;
            };
            if entries.iter().any(|e| e.participant_id == participant_id) {
                continue;
            }
            entries.push(Self {
                participant_id,
                dsp_url: Self::first_text(&catalog, &Self::ORIGINATOR),
                catalog,
            });
        }
        entries
    }

    fn first_text(node: &Value, keys: &[&str]) -> Option<String> {
        keys.iter()
            .filter_map(|k| node.get(*k))
            .find_map(Self::text)
            .filter(|s| !s.is_empty())
    }

    /// A plain string, a `{"@id"}` reference or a `{"@value"}` literal, or the first of a list.
    fn text(value: &Value) -> Option<String> {
        match value {
            Value::String(s) => Some(s.clone()),
            Value::Array(items) => items.iter().find_map(Self::text),
            Value::Object(o) => o
                .get("@id")
                .or_else(|| o.get("@value"))
                .and_then(Self::text),
            _ => None,
        }
    }
}

/// The Federated Catalog's cache, read through its Management API.
#[mockall::automock]
#[async_trait::async_trait]
pub trait FederatedCatalogServiceTrait: Send + Sync {
    /// Whether the agent's config names a Federated Catalog.
    fn is_configured(&self) -> bool;
    /// Every cached catalog, one per participant; none when no Federated Catalog is configured.
    async fn get_all(&self) -> Outcome<Vec<FederatedCatalogEntry>>;
    /// The cached catalog of the participant, if any.
    async fn get(&self, participant_id: &str) -> Outcome<Option<FederatedCatalogEntry>>;
}
