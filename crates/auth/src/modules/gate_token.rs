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

use async_trait::async_trait;
use axum::body::Bytes;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use common_access::facades::auth::grants::VerifiedPeer;
use events::EventActor;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::utils::{hash_token, require_field};
use ymir_gnap::entities::received_grant;
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_gnap::grant_request::GrantKind;
use ymir_gnap::grant_response::{ErrorCode, ErrorResponse, GrantResponse};
use ymir_gnap::GrantStatus;

use crate::services::events::types::GrantChange;
use crate::services::gate_token::types::IssuedToken;
use crate::services::{HasEvents, HasGateToken, HasRepo};

/// The tokens the gate issued to peers: what the other agents check, and their rotation and
/// revocation by the peer (RFC 9635 §6).
#[async_trait]
pub trait GateTokenModule: HasGateToken + HasRepo + HasEvents + Send + Sync + 'static {
    /// The peer behind `token` and the role that handles what it opens, if this connector
    /// issued the token, the grant is approved and the token has not expired; missing-resource
    /// error otherwise. No user: the caller is a DSP endpoint answering the peer.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn verify_token(&self, token: &str) -> Outcome<VerifiedPeer> {
        let token_hash = hash_token(token);
        if let Some(cached) = self.token_cache().get_peer(&token_hash) {
            return Ok(cached);
        }
        let grant = self
            .repo()
            .recv_grant()
            .get_valid_by_final_hash(&token_hash, Utc::now())
            .await?;
        let peer = verified_peer(&grant)?;
        self.token_cache().put_peer(token_hash, &grant, &peer);
        Ok(peer)
    }

    /// The peer behind `token` if it also covers `need`; missing-resource error otherwise.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn authorize(&self, token: &str, need: &AccessNeed) -> Outcome<VerifiedPeer> {
        let token_hash = hash_token(token);
        if let Some(cached) = self.token_cache().get_authorized(&token_hash) {
            if !need.covered_by(&cached.granted) {
                return Err(Errors::missing_resource(
                    &cached.grant_id,
                    "access not granted",
                ));
            }
            return Ok(cached.peer);
        }
        let grant = self
            .repo()
            .recv_grant()
            .get_valid_by_final_hash(&token_hash, Utc::now())
            .await?;
        let granted = self
            .repo()
            .resource_req()
            .get_by_id(&grant.id)
            .await?
            .granted
            .unwrap_or_default();
        let peer = verified_peer(&grant)?;
        self.token_cache()
            .put_authorized(token_hash, &grant, peer.clone(), granted.clone());
        if !need.covered_by(&granted) {
            return Err(Errors::missing_resource(&grant.id, "access not granted"));
        }
        Ok(peer)
    }

    #[tracing::instrument(level = "info", skip_all)]
    async fn manage_rotation(
        &self,
        managing_id: &str,
        payload: Bytes,
        headers: HeaderMap,
    ) -> GrantResponse {
        self.inner_manage_rotation(managing_id, payload, headers)
            .await
            .unwrap_or_else(|e| {
                e.log();
                let error = match ErrorCode::from(&e) {
                    server @ (ErrorCode::ServerError
                    | ErrorCode::UpstreamError
                    | ErrorCode::Other(_)) => server,
                    _ => ErrorCode::InvalidRotation,
                };
                GrantResponse::Error(ErrorResponse::from(error))
            })
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn manage_revocation(
        &self,
        managing_id: &str,
        payload: Bytes,
        headers: HeaderMap,
    ) -> Outcome<()> {
        let grant = self.get_managed_grant(managing_id).await?;
        let interaction = self
            .repo()
            .recv_interaction()
            .get_latest_by_grant(&grant.id)
            .await?;
        self.gate_token().validate_managing_req(
            &grant,
            &interaction,
            "DELETE",
            &payload,
            &headers,
        )?;

        if grant.status == GrantStatus::Approved {
            self.close_grant(grant, GrantChange::Revoked, None).await?;
        }
        Ok(())
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn get_managed_grant(&self, managing_id: &str) -> Outcome<received_grant::Model> {
        let grant = self
            .repo()
            .recv_grant()
            .get_by_managing_id(managing_id)
            .await?;
        if grant.kind != GrantKind::AccessToken {
            return Err(Errors::missing_resource(managing_id, "grant not found"));
        }
        Ok(grant)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn inner_manage_rotation(
        &self,
        managing_id: &str,
        payload: Bytes,
        headers: HeaderMap,
    ) -> Outcome<GrantResponse> {
        let grant = self.get_managed_grant(managing_id).await?;
        let interaction = self
            .repo()
            .recv_interaction()
            .get_latest_by_grant(&grant.id)
            .await?;
        self.gate_token().validate_managing_req(
            &grant,
            &interaction,
            "POST",
            &payload,
            &headers,
        )?;

        if grant.status != GrantStatus::Approved {
            return Err(Errors::security("Grant is not approved"));
        }

        let now = Utc::now();
        let lifetime_reached = match grant.managing_expires_at {
            Some(at) => at <= now,
            None => true,
        };
        if lifetime_reached {
            self.close_grant(grant, GrantChange::Finalized, None)
                .await?;
            return Err(Errors::security("Grant has reached its maximum lifetime"));
        }

        let expected_managing_hash =
            require_field(grant.managing_token_hash.as_ref(), "managing token")?;
        let tokens = self.gate_token().rotate_token(&grant, now)?;
        let mut rotated_grant = grant.clone();
        rotated_grant.final_token_hash = Some(tokens.stored.final_token_hash.clone());
        rotated_grant.final_expires_at = Some(tokens.stored.final_expires_at);
        rotated_grant.managing_token_hash = Some(tokens.stored.managing_token_hash.clone());
        let rotated = self
            .repo()
            .recv_grant()
            .rotate_final(&grant.id, expected_managing_hash, tokens.stored)
            .await?;
        if !rotated {
            return Err(Errors::security("Token was rotated concurrently"));
        }
        self.token_cache().invalidate_grant(&grant.id);
        self.events()
            .recv_grant_change(&rotated_grant, GrantChange::Rotated, None)
            .await;

        let resource_req = self.repo().resource_req().get_by_id(&grant.id).await?;
        Ok(GrantResponse::token_issued(
            resource_req.access_token(tokens.issued.final_token),
            tokens.issued.final_expires_in,
            tokens.issued.manage,
            None,
        ))
    }

    /// New tokens for an approved grant, within its lifetime; the previous ones stop working.
    fn reissue_token(
        &self,
        grant: &mut received_grant::Model,
        now: DateTime<Utc>,
    ) -> Outcome<IssuedToken> {
        let tokens = self.gate_token().rotate_token(grant, now)?;
        grant.final_token_hash = Some(tokens.stored.final_token_hash);
        grant.final_expires_at = Some(tokens.stored.final_expires_at);
        grant.managing_token_hash = Some(tokens.stored.managing_token_hash);
        Ok(tokens.issued)
    }

    /// Ends `grant` with `change`: it is finalized and its tokens stop working.
    async fn close_grant(
        &self,
        mut grant: received_grant::Model,
        change: GrantChange,
        actor: Option<EventActor>,
    ) -> Outcome<received_grant::Model> {
        grant.status = GrantStatus::Finalized;
        grant.ended_at = Some(Utc::now());
        grant.final_token_hash = None;
        grant.managing_token_hash = None;
        let grant = self.repo().recv_grant().update(grant).await?;
        self.token_cache().invalidate_grant(&grant.id);
        self.events().recv_grant_change(&grant, change, actor).await;
        Ok(grant)
    }
}

/// The peer behind an approved grant, as the other agents see it.
fn verified_peer(grant: &received_grant::Model) -> Outcome<VerifiedPeer> {
    let participant_id = require_field(grant.participant_id.as_ref(), "participant_id")?;
    Ok(VerifiedPeer {
        participant_id: participant_id.to_string(),
        role: grant.role.clone(),
        visibility: grant.visibility.clone(),
    })
}
