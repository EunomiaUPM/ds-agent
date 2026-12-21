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

//! Dataplane: carries out transfers for the transfer agent, which registers it and drives it
//! in-process through [`DataplaneManager`].
//!
//! The engine keeps a state machine per role and runs pluggable drivers (HTTP proxy, pub/sub)
//! with credentials looked up in the keystore. It serves a control API under
//! `{api}/transfer-agent/dataplane` and the data proxy on the path advertised in each data address.
//!
//! Modules: [`entities`], [`services`], [`data`], [`cache`], [`http`], [`engine`], [`facade`],
//! [`proxy`] (the HTTP data proxy), [`setup`].

pub mod cache;
pub mod config;
pub mod data;
pub mod engine;
pub mod entities;
pub mod errors;
pub mod event_payloads;
pub mod facade;
pub mod http;
pub mod proxy;
pub mod relay;
pub mod services;
pub mod setup;
pub mod signals;

pub use data::migrations::get_dataplane_migrations;
pub use engine::dataplane_manager::dataplane_commands::{
    DataplaneCommand, DataplaneCommandResponse, DataplaneContinuation,
    DataplaneInitCommandDirection, DataplaneInitCommandTypes,
};
pub use engine::dataplane_manager::dataplane_manager::DataplaneManager;
pub use engine::dataplane_manager::DataplaneAddress;
pub use services::dataplane_transfers::DataplaneTransferServiceTrait;
pub use signals::{
    DataplaneSignalReceiver, DataplaneSignalSender, DEFAULT_SIGNAL_CHANNEL_CAPACITY,
};
