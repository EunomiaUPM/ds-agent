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

//! The driving adapters over mocked services: the management API, catalog import and export,
//! the DSP routes, the public profile routes, the federated catalog and the gRPC mirror.

#[path = "../support/mod.rs"]
mod support;

mod facade_contract;
mod grpc_resources;
mod http_catalog_exchange;
mod http_clauses;
mod http_dsp;
mod http_federation;
mod http_governance;
mod http_odrl_policies;
mod http_policy_templates;
mod http_resource_policies;
mod http_resources;
mod http_schemas;
