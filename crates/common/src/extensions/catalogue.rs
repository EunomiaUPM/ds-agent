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

//! What is registered, for the boot log and `GET /admin/extensions`.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::Value;

use crate::extensions::findings::Finding;
use crate::extensions::{Modality, Origin};

/// What the catalogue says about one frozen entry.
#[derive(Debug, Clone, Serialize)]
pub struct CatalogueEntry {
    pub point: &'static str,
    pub key: String,
    pub origin: Origin,
    pub modality: Modality,
    /// The origin of the piece this one took the place of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<Origin>,
    pub description: String,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub details: Value,
}

/// A package linked into the image.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Package {
    pub name: String,
    pub version: String,
}

/// Every frozen entry of every point, and the notices freezing left.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Catalogue {
    pub packages: Vec<Package>,
    pub entries: Vec<CatalogueEntry>,
    pub findings: Vec<Finding>,
}

impl Catalogue {
    pub(crate) fn push(&mut self, entry: CatalogueEntry) {
        if let Origin::Package { name, version } = &entry.origin {
            let package = Package {
                name: name.clone(),
                version: version.clone(),
            };
            let mut packages: BTreeSet<Package> = self.packages.drain(..).collect();
            packages.insert(package);
            self.packages = packages.into_iter().collect();
        }
        self.entries.push(entry);
    }

    /// Adds what another freeze found, as in a monolith freezing per agent.
    pub fn merge(&mut self, other: Catalogue) {
        for entry in other.entries {
            self.push(entry);
        }
        self.findings.extend(other.findings);
    }

    /// The boot table: one line per entry, then the notices.
    pub fn log(&self) {
        tracing::info!(
            "extensions: {} entries, {} packages",
            self.entries.len(),
            self.packages.len()
        );
        for e in &self.entries {
            let replaces = e
                .replaces
                .as_ref()
                .map(|o| format!(" (replaces {o})"))
                .unwrap_or_default();
            tracing::info!(
                "  {:<22} {:<44} {:<22} {:?}{}",
                e.point,
                e.key,
                e.origin.to_string(),
                e.modality,
                replaces
            );
        }
        for finding in &self.findings {
            tracing::warn!("  {finding}");
        }
    }
}
