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

//! The wire shape of the catalogue.

use serde::Serialize;
use serde_json::Value;

use crate::extensions::catalogue::Catalogue;
use crate::extensions::findings::Finding;
use crate::extensions::Origin;

#[derive(Debug, Serialize)]
pub struct ExtensionsView {
    pub packages: Vec<PackageView>,
    pub entries: Vec<EntryView>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Serialize)]
pub struct PackageView {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Serialize)]
pub struct EntryView {
    pub point: String,
    pub key: String,
    /// `core` or `name@version`.
    pub origin: String,
    pub modality: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    pub description: String,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub details: Value,
}

impl ExtensionsView {
    pub fn assemble(catalogue: &Catalogue) -> Self {
        Self {
            packages: catalogue
                .packages
                .iter()
                .map(|p| PackageView {
                    name: p.name.clone(),
                    version: p.version.clone(),
                })
                .collect(),
            entries: catalogue
                .entries
                .iter()
                .map(|e| EntryView {
                    point: e.point.to_string(),
                    key: e.key.clone(),
                    origin: e.origin.to_string(),
                    modality: serde_json::to_value(e.modality)
                        .ok()
                        .and_then(|v| v.as_str().map(str::to_string))
                        .unwrap_or_default(),
                    replaces: e.replaces.as_ref().map(Origin::to_string),
                    description: e.description.clone(),
                    details: e.details.clone(),
                })
                .collect(),
            findings: catalogue.findings.clone(),
        }
    }
}
