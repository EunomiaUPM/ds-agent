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

//! Extension configuration: gRPC services (B9) and remote data planes (DP2). Native pieces need
//! none.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionsConfig {
    #[serde(default)]
    pub grpc: Vec<GrpcExtensionConfig>,
    #[serde(default)]
    pub dataplanes: Vec<DataPlaneConfig>,
    /// Serves `/dataflows/*`, so another control plane drives our native data plane. Its callers
    /// are not authenticated yet (D8): only inside the internal network.
    #[serde(default)]
    pub serve_dataflows: bool,
}

/// A data plane outside the process, in `transfer.dataplane` next to the native one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DataPlaneConfig {
    pub id: String,
    pub modality: DataPlaneModality,
    pub endpoint: String,
    /// Short keys (`http-pull`) or Data Plane Signaling IRIs. A gRPC one says its own, and its
    /// labels, in `Describe`.
    #[serde(default)]
    pub profiles: Vec<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    /// Whether it enforces the `DataAccess` phase itself; a remote one is not trusted to.
    #[serde(default)]
    pub enforces_data_access: bool,
    /// Base URL where it reaches our `/transfers/:id/*` callbacks, without `/transfers`.
    #[serde(default)]
    pub callback: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DataPlaneModality {
    Dps,
    Grpc,
}

/// A gRPC service bringing left operands, asked what it measures at boot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrpcExtensionConfig {
    pub name: String,
    pub endpoint: String,
    /// Per call; past it the value is unknown.
    #[serde(default = "GrpcExtensionConfig::default_timeout_ms")]
    pub timeout_ms: u64,
    /// Core left operands it may take the place of.
    #[serde(default)]
    pub replaces: Vec<String>,
}

impl GrpcExtensionConfig {
    fn default_timeout_ms() -> u64 {
        200
    }
}
