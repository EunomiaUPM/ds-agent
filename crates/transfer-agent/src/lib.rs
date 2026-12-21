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

//! Transfer agent: the control plane of the DSP transfer process.
//!
//! Peers drive it through the DSP transfer endpoints and the owner through a management API over
//! HTTP and gRPC. It checks agreements with the negotiation agent, reads datasets and connector
//! instances from the catalog, and hands the data side to the dataplane it registers.
//! [`setup::TransferAgentModule`] composes it into a larger process and [`setup::TransferBoot`]
//! runs it as its own service. Its events use the `transfers:` prefix.
//!
//! Modules: [`entities`], [`protocols`] (DSP), [`services`], [`data`], [`http`], [`grpc`],
//! [`setup`].

/// Service id used in logs and telemetry.
pub const SERVICE_NAME: &str = "transfer-agent";
/// Name shown in the boot banner.
pub const SERVICE_BIG_NAME: &str = "Transfer Agent";
/// Domain name of the transfer events.
pub const EVENT_DOMAIN: &str = "transfers";

pub mod config;
pub mod data;
pub mod entities;
pub mod grpc;
pub mod http;
pub mod protocols;
pub mod services;
pub mod setup;

mod errors;
mod transfer_transition;

pub use errors::{TransferConflict, TransferErrors};
pub use transfer_transition::TransferTransitionPayload;
