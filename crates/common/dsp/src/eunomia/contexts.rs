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

//! Eunomia namespace and JSON-LD context URLs.

/// Namespace every eunomia term expands into.
pub const EUNOMIA_NS: &str = "https://w3id.org/eunomia/v1/";

/// Context of the agents' own RPC messages.
pub const EUNOMIA_CONTEXT_URL: &str = "https://w3id.org/eunomia/v1/context.jsonld";
/// Context of the catalog agent's management API: DCAT resources in our own terms.
pub const EUNOMIA_CATALOG_CONTEXT_URL: &str = "https://w3id.org/eunomia/v1/catalog-context.jsonld";
/// Context of the connector API: templates and instances.
pub const EUNOMIA_CONNECTOR_CONTEXT_URL: &str =
    "https://w3id.org/eunomia/v1/connector-context.jsonld";
/// Context of the keystore API: parameters, secrets and the application config.
pub const EUNOMIA_KEYSTORE_CONTEXT_URL: &str =
    "https://w3id.org/eunomia/v1/keystore-context.jsonld";

/// The core vocabulary (an alexandria `OdrlProfile`): the terms a policy may use without a Hub.
pub const EUNOMIA_ODRL_PROFILE: &str = include_str!("../../assets/eunomia/profile.yaml");
