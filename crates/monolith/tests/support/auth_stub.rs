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

//! Peer authentication without wallet or authority: each participant knows the other, and DSP
//! calls carry a fixed token per direction.

use std::sync::Arc;

use chrono::Utc;
use common_access::facades::auth::grants::{GrantsFacadeTrait, PeerToken, VerifiedPeer};
use common_access::facades::auth::participants::ParticipantsFacadeTrait;
use common_access::facades::auth::registry::RegistryFacadeTrait;
use common_access::facades::auth::AuthPorts;
use common_access::registered_dataset;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::Visibility;
use ymir_core::types::access::{RolePath, UserInfo};
use ymir_dataspace::entities::participant;
use ymir_dataspace::ParticipantType;
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

/// What one participant knows: itself, its peer, the token it presents to that peer and the
/// token that peer must present.
pub struct StubAuth {
    me: participant::Model,
    peer: participant::Model,
    /// Token a call to the peer carries (our grant with it).
    outbound_token: String,
    /// Token a call from the peer carries (the grant we gave it).
    inbound_token: String,
    /// Additional onboarded peers (`(token, did)`) for multi-peer authorization tests.
    extra_inbound: Vec<(String, String)>,
    /// Additional management tokens (`(token, user_id, role_path)`) for RBAC tests.
    #[allow(dead_code)]
    extra_users: Vec<(String, String, String)>,
}

impl StubAuth {
    /// Ports where `me` knows `peer`, sends `outbound_token` and accepts `inbound_token`.
    pub fn ports(
        _tenant: &str,
        me: (&str, &str),
        peer: (&str, &str),
        outbound_token: &str,
        inbound_token: &str,
    ) -> AuthPorts {
        Self::ports_with_extras(_tenant, me, peer, outbound_token, inbound_token, vec![])
    }

    /// Like [`ports`](Self::ports), registering extra `(inbound_token, peer_did)` pairs.
    pub fn ports_with_extras(
        _tenant: &str,
        me: (&str, &str),
        peer: (&str, &str),
        outbound_token: &str,
        inbound_token: &str,
        extra_inbound: Vec<(String, String)>,
    ) -> AuthPorts {
        let stub = Arc::new(Self {
            me: Self::mate(me.0, me.1),
            peer: Self::mate(peer.0, peer.1),
            outbound_token: outbound_token.to_string(),
            inbound_token: inbound_token.to_string(),
            extra_inbound,
            extra_users: vec![],
        });
        AuthPorts {
            participants: stub.clone(),
            grants: stub.clone(),
            registry: stub,
        }
    }

    fn mate(did: &str, base_url: &str) -> participant::Model {
        participant::Model {
            participant_id: did.to_string(),
            participant_nick: did.to_string(),
            participant_type: ParticipantType::Agent,
            base_url: base_url.to_string(),
            saved_at: Utc::now(),
            last_interaction: Utc::now(),
            extra_fields: serde_json::json!({}),
        }
    }
}

#[async_trait::async_trait]
impl ParticipantsFacadeTrait for StubAuth {
    async fn get_by_id(&self, _user: &UserInfo, mate_id: String) -> Outcome<participant::Model> {
        if mate_id == self.peer.participant_id {
            Ok(self.peer.clone())
        } else if mate_id == self.me.participant_id {
            Ok(self.me.clone())
        } else {
            Err(Errors::missing_resource(mate_id, "unknown participant"))
        }
    }

    async fn myself(&self) -> Outcome<participant::Model> {
        Ok(self.me.clone())
    }

    async fn get_all(&self, _user: &UserInfo) -> Outcome<Vec<participant::Model>> {
        Ok(vec![self.peer.clone()])
    }
}

#[async_trait::async_trait]
impl RegistryFacadeTrait for StubAuth {
    /// Nothing to register: the stub grants every dataset.
    async fn sync_datasets(&self, _datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        Ok(())
    }

    async fn upsert_datasets(&self, _datasets: Vec<registered_dataset::Model>) -> Outcome<()> {
        Ok(())
    }

    async fn unregister_datasets(&self, _ids: Vec<String>) -> Outcome<()> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl GrantsFacadeTrait for StubAuth {
    async fn verify_token(&self, token: String) -> Outcome<VerifiedPeer> {
        if token == self.inbound_token {
            Ok(VerifiedPeer {
                participant_id: self.peer.participant_id.clone(),
                role: RolePath::root(),
                visibility: Visibility::Public,
            })
        } else if let Some((_, did)) = self.extra_inbound.iter().find(|(t, _)| *t == token) {
            Ok(VerifiedPeer {
                participant_id: did.clone(),
                role: RolePath::root(),
                visibility: Visibility::Public,
            })
        } else {
            Err(Errors::unauthorized("unknown peer token"))
        }
    }

    async fn authorize(&self, token: String, _need: AccessNeed) -> Outcome<VerifiedPeer> {
        self.verify_token(token).await
    }

    async fn peer_token(
        &self,
        _user: &UserInfo,
        participant_id: String,
        _need: AccessNeed,
        _requested: bool,
    ) -> Outcome<PeerToken> {
        if participant_id == self.peer.participant_id {
            Ok(PeerToken::Ready(self.outbound_token.clone()))
        } else {
            Err(Errors::missing_resource(participant_id, "unknown peer"))
        }
    }

    async fn pending_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
    ) -> Outcome<PeerToken> {
        self.peer_token(user, participant_id, need, true).await
    }

    async fn refresh_peer_token(
        &self,
        user: &UserInfo,
        participant_id: String,
        need: AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        self.peer_token(user, participant_id, need, requested).await
    }

    async fn held_peer_token(
        &self,
        _user: &UserInfo,
        participant_id: String,
        _need: AccessNeed,
    ) -> Outcome<Option<String>> {
        Ok((participant_id == self.peer.participant_id).then(|| self.outbound_token.clone()))
    }
}

/// Management API validator: the token `owner` is the root of the participant, acting with the
/// participant's tenant as its id (stage A: processes a peer opens belong to the root).
pub struct OwnerValidator {
    pub tenant: String,
}

#[async_trait::async_trait]
impl OauthTokenValidatorTrait for OwnerValidator {
    async fn validate_token<'a>(&self, token: Option<&'a str>) -> Outcome<UserInfo> {
        match token {
            Some("owner") => Ok(UserInfo::new(
                self.tenant.clone(),
                None,
                RolePath::root(),
                serde_json::Map::new(),
            )),
            Some("org-a-user") => Ok(UserInfo::new(
                "user-org-a".to_string(),
                None,
                "/admin/orgA".parse().expect("valid role"),
                serde_json::Map::new(),
            )),
            Some("org-b-user") => Ok(UserInfo::new(
                "user-org-b".to_string(),
                None,
                "/admin/orgB".parse().expect("valid role"),
                serde_json::Map::new(),
            )),
            _ => Err(Errors::unauthorized("invalid token")),
        }
    }
}
