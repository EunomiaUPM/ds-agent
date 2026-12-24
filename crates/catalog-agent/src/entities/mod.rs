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

//! The catalog's domain: resources as RDF graphs, offers, templates, the commands and filters
//! over them, and what their events carry. Nothing here knows about the database or HTTP.

pub mod admin_document;
pub mod auth_projection;
pub mod catalog_resource;
pub mod clauses;
pub mod commands;
pub mod dataset_offering;
pub mod effective_offer;
pub mod errors;
pub mod filters;
pub mod findings;
pub mod governance;
pub mod graph;
pub mod import_plan;
pub mod jsonld;
pub mod odrl_offer;
pub mod policy_composition;
pub mod policy_definition;
pub mod policy_instantiation;
pub mod policy_templates;
pub mod resource;
pub mod resource_kind;
pub mod resource_set;
pub mod schemas;
pub mod vocab;
