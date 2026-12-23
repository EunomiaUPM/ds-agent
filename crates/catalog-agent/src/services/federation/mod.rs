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

//! The federated catalog this agent enrols in (G1) and reads (G3). Enrolling and asking for read
//! access go through auth's peer connections; this only describes the catalog and reads it.

pub mod service;
pub mod views;

use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

use crate::services::federation::views::{FederatedCatalogView, FederationView};

#[mockall::automock]
#[async_trait::async_trait]
pub trait FederationServiceTrait: Send + Sync {
    /// The configured catalog, from its DID document; not found when none is configured.
    async fn describe(&self) -> Outcome<FederationView>;
    /// The enrolled participants and their crawled catalogs, read with the token `user` holds;
    /// forbidden without read access.
    async fn read(&self, user: &UserInfo) -> Outcome<FederatedCatalogView>;
}
