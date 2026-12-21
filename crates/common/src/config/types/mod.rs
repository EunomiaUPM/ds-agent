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

//! Pieces shared by the agent configs and their traits.

pub mod agreement_limits;
pub mod cache;
mod datahub;
mod entity_client;
mod federated_catalog;
mod gaia_config;
pub mod min_known_config;
mod oid4vp_service;
pub mod roles;
pub mod traits;

pub use datahub::DatahubConfig;
pub use entity_client::*;
pub use federated_catalog::FederatedCatalogConfig;
pub use gaia_config::{AddressInfo, GaiaConfig, LegalPersonInfo};
pub use oid4vp_service::Oid4VpService;
