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

/// A compliance extension a Gaia-X Dispatcher routes to, as its `/extensions` describes it.
#[derive(Deserialize, Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct DispatcherExtension {
    pub trust_scope: String,
    #[serde(default)]
    pub name: Option<String>,
    /// `None` when the extension takes any.
    #[serde(default)]
    pub compliance_levels: Option<Vec<String>>,
    #[serde(default)]
    pub oid4vc: bool,
}

/// The Dispatcher at `url`, the extensions it lists.
#[derive(Deserialize, Debug, Clone)]
pub struct DispatcherQuery {
    pub url: String,
}

/// A Dispatcher's OID4VP request to start: its trust scope and, for Loire, the level.
#[derive(Deserialize, Debug, Clone)]
pub struct DispatcherAuthorize {
    pub url: String,
    pub trust_scope: String,
    #[serde(default)]
    pub compliance_level: Option<String>,
    #[serde(default)]
    pub vcid: Option<String>,
}

/// What came of presenting to a Gaia-X Dispatcher: the credential, or where it sends the holder.
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct DispatcherOutcome {
    pub received: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
}
