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

//! Connector service: templates that describe how to reach an external system, and the
//! instances that bind a template to concrete parameters and secrets.
//!
//! Templates carry `{{__PARAM__}}` placeholders that each instance fills in; secrets can be
//! resolved from the keystore at runtime. There is no binary: the catalog agent mounts
//! [`ConnectorModule`] under `{api}/connector`. What other agents need, templates, instances and
//! the facade to read them, is in `connector_api`. The DSL is described in `DESIGN.md`.
//!
//! Modules: [`services`], [`data`], [`http`], [`facades`], [`setup`].

pub mod config;
pub mod data;
pub mod entities;
pub mod facades;
pub mod http;
pub mod services;
pub mod setup;

pub use data::migrations::get_connector_migrations;
pub use data::repo_traits::connector_instance_repo::ConnectorInstanceRepoTrait;
pub use entities::errors::ConnectorErrors;
pub use facades::local::ConnectorInstanceLocalFacade;
pub use services::connector_instance::ConnectorInstanceServiceTrait;
pub use services::connector_template::ConnectorTemplateServiceTrait;
pub use services::connector_template::MockConnectorTemplateServiceTrait;
pub use setup::{ConnectorModule, ConnectorPorts};
