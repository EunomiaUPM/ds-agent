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

//! Use cases: resources, their closures, offers, templates, offerings, peer catalogs, the main
//! catalog, the doctor, projections, imports and the events they emit.

pub mod catalog_import;
pub mod clauses;
pub mod closure;
pub mod dataset_offerings;
pub mod doctor;
pub mod effective_offers;
pub mod events;
pub mod federation;
pub mod governance;
pub mod main_catalog;
pub mod odrl_policies;
pub mod peer_catalogs;
pub mod policy_composition;
pub mod policy_templates;
pub mod projection;
pub mod registry;
pub mod resource_policies;
pub mod resources;
pub mod schemas;
