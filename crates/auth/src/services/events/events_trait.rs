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
use events::EventActor;
use ymir_gnap::entities::{received_grant, sent_grant};
use ymir_oid4vc::entities::{received_verification, sent_verification};

use super::types::{GrantAction, GrantChange, VerificationAction};

/// Publishes the events of the auth flows; one that fails is logged, never an error of the request.
#[mockall::automock]
#[async_trait]
pub trait AuthEventsTrait: Send + Sync + 'static {
    /// Emits a lifecycle event for a received GNAP grant request or update.
    async fn recv_grant(
        &self,
        grant: &received_grant::Model,
        action: GrantAction,
        actor: Option<EventActor>,
        reason: Option<String>,
    );

    /// Emits `change` of an outgoing GNAP grant.
    async fn sent_grant_change(&self, grant: &sent_grant::Model, change: GrantChange);

    /// Emits a typed lifecycle event for an outgoing GNAP grant request.
    async fn sent_grant(
        &self,
        grant: &sent_grant::Model,
        action: GrantAction,
        reason: Option<String>,
    );

    /// Emits `change` of a received GNAP grant.
    async fn recv_grant_change(
        &self,
        grant: &received_grant::Model,
        change: GrantChange,
        actor: Option<EventActor>,
    );

    /// Emits an incoming OID4VP verification event with fingerprinted VC material.
    async fn recv_verification(
        &self,
        grant: &received_grant::Model,
        verification: &received_verification::Model,
        action: VerificationAction,
        failure_reason: Option<String>,
    );

    /// Emits an outgoing OID4VP presentation event for a client-initiated grant.
    async fn sent_verification(
        &self,
        grant: &sent_grant::Model,
        verification: &sent_verification::Model,
        action: VerificationAction,
    );

    /// Emits an attestation issuance event when self-attested Gaia credentials are stored.
    async fn gaia_self_issued(&self, vc_types: Vec<String>);

    /// Emits a credential a Gaia-X service (compliance, Notary) issued to this connector.
    async fn gaia_received(&self, credential_id: &str, vc_type: String);
}
