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

use axum::body::Bytes;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use ymir_core::errors::Outcome;
use ymir_gnap::entities::{received_grant, received_interaction};

use super::types::{IssuedToken, NewTokens};

/// Issuing, rotating and checking the management of the tokens the gate gives peers.
#[mockall::automock]
pub trait GateTokenTrait: Send + Sync + 'static {
    /// The grant's first tokens, kept in it; what to hand to the peer.
    fn issue_token(&self, grant: &mut received_grant::Model, now: DateTime<Utc>) -> IssuedToken;
    /// New tokens for the grant, within the lifetime of its managing token.
    fn rotate_token(&self, grant: &received_grant::Model, now: DateTime<Utc>)
        -> Outcome<NewTokens>;
    /// A rotation or revocation signed with the grant's key and its managing token.
    fn validate_managing_req(
        &self,
        grant: &received_grant::Model,
        interaction: &received_interaction::Model,
        method: &str,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<()>;
}
