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

//! GNAP access tokens between this connector and its peers, one per direction.
//!
//! A token a peer presents was issued by this connector's gatekeeper and lives in a received
//! grant; a token this connector presents to a peer was issued by that peer and lives in a sent
//! grant of the user who asked for it. A token is only valid in the direction it was issued.

use async_trait::async_trait;
use common_dsp::DspActor;
use serde::{Deserialize, Serialize};
use ymir_core::errors::Outcome;
use ymir_core::types::access::{RolePath, UserInfo, Visibility};
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_oauth::Owner;

/// Who a verified peer token belongs to, as the DSP endpoints need it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VerifiedPeer {
    /// The peer's participant id (its DID).
    pub participant_id: String,
    /// Role that handles what the peer opens with this token (e.g. an inbound negotiation).
    pub role: RolePath,
    /// Who else sees what the peer opens, as its grant says.
    #[serde(default = "public")]
    pub visibility: Visibility,
}

fn public() -> Visibility {
    Visibility::Public
}

impl From<&VerifiedPeer> for DspActor {
    fn from(peer: &VerifiedPeer) -> Self {
        DspActor::Peer {
            participant_id: peer.participant_id.clone(),
        }
    }
}

impl VerifiedPeer {
    /// Owner of what the peer opens: nobody, handled by the role of its grant and seen as the
    /// grant says.
    pub fn owner(&self) -> Owner {
        Owner::team(self.role.clone(), self.visibility.clone())
    }
}

#[mockall::automock]
#[async_trait]
/// Tokens of the GNAP grants with peers, for the DSP endpoints and calls.
pub trait GrantsFacadeTrait: Send + Sync {
    /// The peer behind `token`, if this connector issued it and the grant is approved; fails
    /// otherwise (the DSP endpoint then rejects the call).
    async fn verify_token(&self, token: String) -> Outcome<VerifiedPeer>;

    /// Like `verify_token`, if the token also covers `need`; fails otherwise.
    async fn authorize(&self, token: String, need: AccessNeed) -> Outcome<VerifiedPeer>;

    /// The token `user` presents to `participant_id`: the one of its own approved grant with that
    /// peer, even if a colleague has another, widened when it does not cover `need`. Without one,
    /// a grant is requested on the user's behalf and the answer is `Pending` until it completes.
    /// `requested` says whether the grant is for something this connector asks for (`true`) or
    /// answers (`false`).
    async fn peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken>;

    /// How the grant that `peer_token` left `Pending` goes, for who waits for it. It never requests
    /// another grant: one that ended without access is a forbidden error with the reason, instead
    /// of being asked for again.
    async fn pending_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
    ) -> Outcome<PeerToken>;

    async fn refresh_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken>;

    /// The token `user` already holds towards `participant_id`, if its grant covers `need`; never
    /// asks the peer for anything.
    async fn held_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
    ) -> Outcome<Option<String>>;
}

#[derive(Debug, Clone, PartialEq)]
pub enum PeerToken {
    Ready(String),
    Pending,
}

/// Body of the auth agent's token verification call.
#[derive(Debug, Serialize, Deserialize)]
pub struct VerifyTokenRequest {
    pub token: String,
}

/// Body of the auth agent's call checking that a token covers what a DSP call needs.
#[derive(Debug, Serialize, Deserialize)]
pub struct AuthorizeTokenRequest {
    pub token: String,
    pub need: AccessNeed,
}

/// Body of the auth agent's call for the token a user already holds towards a peer.
#[derive(Debug, Serialize, Deserialize)]
pub struct HeldTokenRequest {
    pub need: AccessNeed,
}

/// Body of the auth agent's call following a grant that is still pending.
#[derive(Debug, Serialize, Deserialize)]
pub struct PendingTokenRequest {
    pub need: AccessNeed,
}

/// Body of the auth agent's calls for a token towards a peer.
#[derive(Debug, Serialize, Deserialize)]
pub struct PeerTokenRequest {
    pub need: AccessNeed,
    #[serde(default = "requested_by_default")]
    pub requested: bool,
}

fn requested_by_default() -> bool {
    true
}
