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

//! Canonical event adapters for identity, verification, and credential issuance flows in `auth`.

use std::sync::Arc;

use async_trait::async_trait;
use events::{
    ActorType, EventActor, EventAttestation, EventContext, EventSinkTrait, TypedEventSink,
};
use ymir_gnap::entities::received_grant;
use ymir_gnap::entities::sent_grant;
use ymir_gnap::GrantStatus;
use ymir_oauth::Owner;
use ymir_oid4vc::entities::received_verification;
use ymir_oid4vc::entities::sent_verification;
use ymir_oid4vc::verification::VerificationStatus;
use ymir_vc::types::VcTypeConfig;

use super::types::{
    CredentialIssuancePayload, GrantAction, GrantChange, GrantDirection, IdentityGrantPayload,
    IssuanceAction, VerificationAction, VerificationDirection, VerificationPayload,
};
use super::AuthEventsTrait;

/// Publishes the events of the auth flows; one that fails is logged, never an error of the request.
pub struct AuthEvents {
    sink: Arc<dyn EventSinkTrait>,
}

impl AuthEvents {
    pub fn new(sink: Arc<dyn EventSinkTrait>) -> Self {
        Self { sink }
    }

    /// Computes ownership visibility for an incoming received grant.
    fn recv_owner(grant: &received_grant::Model) -> Owner {
        Owner::team(grant.role.clone(), grant.visibility.clone())
    }

    /// Computes ownership visibility for an outgoing sent grant.
    fn sent_owner(grant: &sent_grant::Model) -> Owner {
        Owner::new(
            grant.user_id.clone(),
            grant.role.clone(),
            grant.visibility.clone(),
        )
    }

    fn vc_types(cfgs: Option<&[VcTypeConfig]>) -> Vec<String> {
        cfgs.map(|items| items.iter().map(ToString::to_string).collect())
            .unwrap_or_default()
    }

    fn grant_status_str(status: &GrantStatus) -> &'static str {
        match status {
            GrantStatus::Processing => "Processing",
            GrantStatus::Pending => "Pending",
            GrantStatus::Approved => "Approved",
            GrantStatus::Finalized => "Finalized",
        }
    }

    fn verification_status_str(status: &VerificationStatus) -> &'static str {
        match status {
            VerificationStatus::Pending => "Pending",
            VerificationStatus::Verified => "Verified",
            VerificationStatus::Failed => "Failed",
            VerificationStatus::Refused => "Refused",
            VerificationStatus::Expired => "Expired",
        }
    }
}

#[async_trait]
impl AuthEventsTrait for AuthEvents {
    /// Emits a lifecycle event for a received GNAP grant request or update.
    async fn recv_grant(
        &self,
        grant: &received_grant::Model,
        action: GrantAction,
        actor: Option<EventActor>,
        reason: Option<String>,
    ) {
        let payload = IdentityGrantPayload {
            action,
            grant_id: grant.id.clone(),
            direction: GrantDirection::Received,
            kind: grant.kind.to_string(),
            status: Self::grant_status_str(&grant.status).to_string(),
            previous_status: None,
            peer_participant_id: grant.participant_id.clone(),
            peer_participant_nick: Some(grant.participant_nick.clone()),
            vc_types: Self::vc_types(grant.vc_type_config.as_deref()),
            token_fingerprint: grant
                .final_token_hash
                .as_deref()
                .map(IdentityGrantPayload::fingerprint_token),
            expires_at: grant.final_expires_at,
            reason,
        };
        let actor = actor.or_else(|| {
            grant
                .participant_id
                .as_deref()
                .map(|did| EventActor::peer(did, None))
        });
        let mut ctx = EventContext::for_owner(Self::recv_owner(grant))
            .with_grant_id(&grant.id)
            .with_correlation(&grant.id);
        if let Some(a) = actor {
            ctx = ctx.with_actor(a);
        }
        if let Some(did) = grant.participant_id.as_deref() {
            ctx = ctx.with_peer_id(did);
        }
        self.sink.emit_or_warn(&ctx, &payload).await;
    }

    /// Emits `change` of an outgoing GNAP grant.
    async fn sent_grant_change(&self, grant: &sent_grant::Model, change: GrantChange) {
        let reason = change.reason().map(str::to_string);
        self.sent_grant(grant, change.action(), reason).await;
    }

    /// Emits a typed lifecycle event for an outgoing GNAP grant request.
    async fn sent_grant(
        &self,
        grant: &sent_grant::Model,
        action: GrantAction,
        reason: Option<String>,
    ) {
        let payload = IdentityGrantPayload {
            action,
            grant_id: grant.id.clone(),
            direction: GrantDirection::Requested,
            kind: grant.kind.to_string(),
            status: Self::grant_status_str(&grant.status).to_string(),
            previous_status: None,
            peer_participant_id: Some(grant.participant_id.clone()),
            peer_participant_nick: Some(grant.participant_nick.clone()),
            vc_types: Self::vc_types(grant.vc_type_config.as_deref()),
            token_fingerprint: grant
                .final_token
                .as_deref()
                .map(IdentityGrantPayload::fingerprint_token),
            expires_at: grant.final_expires_at,
            reason,
        };
        let actor = EventActor {
            actor_type: ActorType::HumanUser,
            id: grant.user_id.clone(),
            participant_id: None,
            role: Some(grant.role.to_string()),
        };
        let ctx = EventContext::for_owner(Self::sent_owner(grant))
            .with_actor(actor)
            .with_grant_id(&grant.id)
            .with_correlation(&grant.id)
            .with_peer_id(&grant.participant_id);
        self.sink.emit_or_warn(&ctx, &payload).await;
    }

    /// Emits `change` of a received GNAP grant.
    async fn recv_grant_change(
        &self,
        grant: &received_grant::Model,
        change: GrantChange,
        actor: Option<EventActor>,
    ) {
        let reason = change.reason().map(str::to_string);
        self.recv_grant(grant, change.action(), actor, reason).await;
    }

    /// Emits an incoming OID4VP verification event with fingerprinted VC material.
    async fn recv_verification(
        &self,
        grant: &received_grant::Model,
        verification: &received_verification::Model,
        action: VerificationAction,
        failure_reason: Option<String>,
    ) {
        let presented_vc_ids = verification
            .vcs
            .iter()
            .map(|vc| IdentityGrantPayload::fingerprint_token(vc))
            .collect();
        let payload = VerificationPayload {
            action,
            grant_id: verification.grant_id.clone(),
            verification_id: verification.state.clone(),
            direction: VerificationDirection::Incoming,
            holder_did: verification.holder.clone(),
            verifier_did: None,
            vc_types: verification
                .vc_type
                .iter()
                .map(ToString::to_string)
                .collect(),
            presented_vc_ids,
            status: Self::verification_status_str(&verification.status).to_string(),
            failure_reason,
        };
        let mut ctx = EventContext::for_owner(Self::recv_owner(grant))
            .with_grant_id(&grant.id)
            .with_correlation(&grant.id);
        if let Some(holder) = verification.holder.as_deref() {
            ctx = ctx
                .with_actor(EventActor::peer(holder, None))
                .with_peer_id(holder);
            if matches!(action, VerificationAction::Verified) {
                if let Some(vpt) = verification.vpt.as_deref() {
                    ctx = ctx.with_attestation(EventAttestation::from_material_digest(
                        "jwt_vp_json",
                        holder,
                        vpt,
                    ));
                }
            }
        }
        self.sink.emit_or_warn(&ctx, &payload).await;
    }

    /// Emits an outgoing OID4VP presentation event for a client-initiated grant.
    async fn sent_verification(
        &self,
        grant: &sent_grant::Model,
        verification: &sent_verification::Model,
        action: VerificationAction,
    ) {
        let payload = VerificationPayload {
            action,
            grant_id: verification.grant_id.clone(),
            verification_id: verification.id.clone(),
            direction: VerificationDirection::Outgoing,
            holder_did: None,
            verifier_did: Some(grant.participant_id.clone()),
            vc_types: Self::vc_types(grant.vc_type_config.as_deref()),
            presented_vc_ids: Vec::new(),
            status: Self::verification_status_str(&verification.status).to_string(),
            failure_reason: verification.reason.clone(),
        };
        let actor = EventActor {
            actor_type: ActorType::HumanUser,
            id: grant.user_id.clone(),
            participant_id: None,
            role: Some(grant.role.to_string()),
        };
        let ctx = EventContext::for_owner(Self::sent_owner(grant))
            .with_actor(actor)
            .with_grant_id(&grant.id)
            .with_correlation(&grant.id)
            .with_peer_id(&grant.participant_id);
        self.sink.emit_or_warn(&ctx, &payload).await;
    }

    /// Emits an attestation issuance event when self-attested Gaia credentials are stored.
    async fn gaia_self_issued(&self, vc_types: Vec<String>) {
        let payload = CredentialIssuancePayload {
            action: IssuanceAction::Issued,
            grant_id: "gaia-self-attestation".to_string(),
            credential_id: "gaia-self-attested".to_string(),
            issuer_did: None,
            holder_did: None,
            subject_name: None,
            vc_types,
            issued: true,
            format: Some("JwtVcJson".to_string()),
        };
        let ctx = EventContext::for_owner(Owner::connector()).with_actor(EventActor::system());
        self.sink.emit_or_warn(&ctx, &payload).await;
    }

    /// Emits a credential a Gaia-X service (compliance, Notary) issued to this connector.
    async fn gaia_received(&self, credential_id: &str, vc_type: String) {
        let payload = CredentialIssuancePayload {
            action: IssuanceAction::Issued,
            grant_id: "gaia-service".to_string(),
            credential_id: credential_id.to_string(),
            issuer_did: None,
            holder_did: None,
            subject_name: None,
            vc_types: vec![vc_type],
            issued: true,
            format: Some("JwtVcJson".to_string()),
        };
        let ctx = EventContext::for_owner(Owner::connector()).with_actor(EventActor::system());
        self.sink.emit_or_warn(&ctx, &payload).await;
    }
}
