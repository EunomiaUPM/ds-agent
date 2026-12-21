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

//! Protocol services: GNAP gatekeeper and peer connector, VC requester, callbacks, Gaia-X.

pub mod callback;
mod constant_time;
pub mod events;
pub mod gaia_self_attester;
pub mod gate_token;
pub mod gatekeeper;
mod gnap_signer;
mod has_service_trait;
pub mod peer_connector;
pub mod vc_requester;

pub use constant_time::constant_time_eq;
pub use gnap_signer::GnapSigner;
pub use has_service_trait::*;
