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

//! Negotiation agent: the DSP contract negotiation state machine, with its offers; it hosts the
//! agreement agent, which keeps the agreements it signs.
//!
//! Peers drive it through the DSP negotiation endpoints, users through eunomia RPC, and the owner
//! through a management API over HTTP and gRPC. Published offers come from the catalog contract.
//! [`setup::NegotiationAgentModule`] composes it into a larger process and
//! [`setup::NegotiationAgentBoot`] runs it as its own service. Other crates get its migrations,
//! [`OfferView`] from the root; its events use the `negotiations:` prefix.
//!
//! Modules: [`entities`], [`services`], [`data`], [`protocols`] (DSP), [`http`], [`grpc`],
//! [`setup`].

pub mod config;
pub mod data;
pub mod entities;
pub mod grpc;
pub mod http;
pub mod protocols;
pub mod services;
pub mod setup;

mod errors;
mod negotiation_transition;

pub use errors::{NegotiationConflict, NegotiationErrors};
pub use negotiation_transition::NegotiationTransitionPayload;

/// Domain name of the negotiation events.
pub const EVENT_DOMAIN: &str = "negotiations";
/// Service id used in logs and telemetry.
pub const SERVICE_NAME: &str = "negotiation-agent";
/// Name shown in the boot banner.
pub const SERVICE_BIG_NAME: &str = "Negotiation Agent";

pub use data::sea_orm::migrations::get_negotiation_agent_migrations;
pub use services::offer::views::OfferView;
