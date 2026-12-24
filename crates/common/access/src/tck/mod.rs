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

//! The DSP TCK at door 1: a decorator of the grants, chosen when the agent is composed.

pub mod peer;

use std::sync::Arc;

use async_trait::async_trait;
use auth_api::{AuthPorts, GrantsFacadeTrait, PeerToken, VerifiedPeer};
use ymir_core::errors::Outcome;
use ymir_core::types::access::{RolePath, UserInfo, Visibility};
use ymir_gnap::grant_request::access::AccessNeed;

use crate::tck::peer::TckPeer;

/// Grants that also know the TCK: its id is its token, both ways. Nothing else asks for the TCK.
pub struct TckGrants {
    inner: Arc<dyn GrantsFacadeTrait>,
}

impl TckGrants {
    /// `ports` with grants that also know the TCK when TCK mode is on (never in prod).
    pub fn over(mut ports: AuthPorts, is_prod: bool) -> AuthPorts {
        ports.grants = Self::wrap(ports.grants, TckPeer::enabled_for(is_prod));
        ports
    }

    /// `inner` wrapped when TCK mode is on, as is otherwise.
    pub fn wrap(inner: Arc<dyn GrantsFacadeTrait>, enabled: bool) -> Arc<dyn GrantsFacadeTrait> {
        if enabled {
            tracing::warn!("TCK mode: the TCK's id is accepted as its token");
            Arc::new(Self { inner })
        } else {
            inner
        }
    }

    fn is_tck(id: &str) -> bool {
        id == TckPeer::PARTICIPANT_ID
    }

    fn tck() -> VerifiedPeer {
        VerifiedPeer {
            participant_id: TckPeer::PARTICIPANT_ID.to_string(),
            role: RolePath::root(),
            visibility: Visibility::Public,
        }
    }
}

#[async_trait]
impl GrantsFacadeTrait for TckGrants {
    async fn verify_token(&self, token: String) -> Outcome<VerifiedPeer> {
        if Self::is_tck(&token) {
            return Ok(Self::tck());
        }
        self.inner.verify_token(token).await
    }

    async fn authorize(&self, token: String, need: AccessNeed) -> Outcome<VerifiedPeer> {
        if Self::is_tck(&token) {
            return Ok(Self::tck());
        }
        self.inner.authorize(token, need).await
    }

    async fn peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        if Self::is_tck(&participant_id) {
            return Ok(PeerToken::Ready(participant_id));
        }
        self.inner
            .peer_token(user, participant_id, need, requested)
            .await
    }

    async fn pending_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
    ) -> Outcome<PeerToken> {
        if Self::is_tck(&participant_id) {
            return Ok(PeerToken::Ready(participant_id));
        }
        self.inner
            .pending_peer_token(user, participant_id, need)
            .await
    }

    async fn refresh_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        if Self::is_tck(&participant_id) {
            return Ok(PeerToken::Ready(participant_id));
        }
        self.inner
            .refresh_peer_token(user, participant_id, need, requested)
            .await
    }

    async fn held_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
    ) -> Outcome<Option<String>> {
        if Self::is_tck(&participant_id) {
            return Ok(Some(participant_id));
        }
        self.inner.held_peer_token(user, participant_id, need).await
    }
}
