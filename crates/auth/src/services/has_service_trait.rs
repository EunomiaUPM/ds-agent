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

use std::sync::Arc;

use ymir_core::config::address::ApiAddress;
use ymir_core::errors::Outcome;

use super::callback::CallbackTrait;
use super::events::AuthEventsTrait;
use super::gaia_self_attester::GaiaServicesTrait;
use super::gate_token::{cache::TokenCacheTrait, GateTokenTrait};
use super::gatekeeper::GateKeeperTrait;
use super::peer_connector::PeerConnectorTrait;
use super::vc_requester::VcRequesterTrait;
use crate::data::AuthRepoTrait;

/// Where this agent is served, for the default methods of the modules.
pub trait HasAddress {
    fn address(&self) -> &ApiAddress;
}

/// Access to the repositories.
pub trait HasRepo {
    fn repo(&self) -> Arc<dyn AuthRepoTrait>;
}

/// Access to the peer connector.
pub trait HasPeerConnector {
    fn peer_connector(&self) -> Arc<dyn PeerConnectorTrait>;
}

/// Access to the callback service.
pub trait HasCallback {
    fn callback(&self) -> Arc<dyn CallbackTrait>;
}

/// Access to the gatekeeper.
pub trait HasGateKeeper {
    fn gatekeeper(&self) -> Arc<dyn GateKeeperTrait>;
}

/// Access to the tokens the gate issues and their cache.
pub trait HasGateToken {
    fn gate_token(&self) -> Arc<dyn GateTokenTrait>;
    fn token_cache(&self) -> Arc<dyn TokenCacheTrait>;
}

/// Access to the VC requester.
pub trait HasVcRequester {
    fn vc_requester(&self) -> Arc<dyn VcRequesterTrait>;
}

/// Access to Gaia-X self-attestation and its issuer; an error when they are not configured.
pub trait HasGaia {
    fn gaia(&self) -> Outcome<Arc<dyn GaiaServicesTrait>>;
}

/// Access to the events of the auth flows.
pub trait HasEvents {
    fn events(&self) -> Arc<dyn AuthEventsTrait>;
}
