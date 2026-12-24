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

//! What the catalog offers to other agents: its datasets, distributions, offers and governance, in
//! its process or over its API (feature `remote`). The catalog itself is in `catalog_agent`.

mod facade;
#[cfg(feature = "remote")]
mod remote;
mod views;

pub use facade::{CatalogFacadeTrait, MockCatalogFacadeTrait};
#[cfg(feature = "remote")]
pub use remote::CatalogRemoteFacade;
pub use views::{Capability, CatalogDataset, CatalogDistribution, CatalogGovernance, CatalogOffer};
