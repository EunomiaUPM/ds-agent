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

//! Catalog-agent domain logic that lives in structs: documents, graphs, compaction, templates.

#[path = "../support/mod.rs"]
mod support;

mod admin_document;
mod auth_projection;
mod compaction;
mod effective_offer;
mod graph;
mod import_plan;
mod peers;
mod policy_composition;
mod policy_parameters;
mod resource;
mod resource_kind;
mod resource_set;
