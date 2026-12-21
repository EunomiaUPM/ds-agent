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

use crate::types::token::IssuedToken;
use async_trait::async_trait;
use axum::body::Bytes;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use ymir_core::errors::Outcome;
use ymir_core::types::oauth::RolePath;
use ymir_core::types::participants::{ParticipantType, Visibility};
use ymir_data::entities::received::grant::FinalRotation;
use ymir_data::entities::received::{grant, interaction};
use ymir_data::entities::shared::{participant, participant_relation, resource_req};
use ymir_gnap::grant_request::client::Client;
use ymir_gnap::grant_request::interact::InteractRequest;
use ymir_gnap::grant_request::{GrantRequest, GrantRequestKind};
use ymir_gnap::{InteractionFinishResponse, ModifyRequest};
use ymir_vc::{VcRequirement, VcType};

/// Gatekeeper side of GNAP: building and checking what peers send.
#[mockall::automock]
#[async_trait]
pub trait GateKeeperTrait: Send + Sync + 'static {
    /// The credentials asked of every peer (the base), followed by `extras` not already in it.
    fn required_vcs(&self, extras: &[VcType]) -> Vec<VcRequirement>;
    /// New received grant; `class_id` is the class the peer claims (its nick). Without a `role`
    /// the root handles it, and without a `visibility` it is public: once stored, a grant always
    /// has both.
    /// The grant of a request; `participant_type` is what the peer claims to be in its client
    /// `display` (an agent unless it claims to be a catalog).
    fn build_grant_plan(
        &self,
        role: Option<RolePath>,
        visibility: Option<Visibility>,
        class_id: Option<String>,
        participant_type: ParticipantType,
    ) -> Outcome<grant::Plan>;
    fn build_resource_req_plan(
        &self,
        id: &str,
        grant_request_kind: GrantRequestKind,
    ) -> Outcome<resource_req::Model>;
    fn build_interaction_plan(
        &self,
        id: &str,
        client: Client,
        interact: Option<InteractRequest>,
    ) -> Outcome<interaction::Plan>;
    /// New interaction of a grant being modified, with its key and continuation URI.
    fn build_round_plan(
        &self,
        previous: &interaction::Model,
        interact: Option<InteractRequest>,
    ) -> Outcome<interaction::Plan>;
    /// Participant record of the peer once verified.
    /// The verified peer, of the type its grant claimed.
    fn build_mate_plan(
        &self,
        holder: &str,
        nick: &str,
        base_url: &str,
        participant_type: ParticipantType,
    ) -> participant::Plan;
    /// Private relation of the verification with the verified peer, under `role`.
    fn build_mate_rel_plan(&self, role: &RolePath, holder: &str) -> participant_relation::Model;
    /// Parses a grant request; only HTTP signature key proofs are accepted.
    fn validate_grant_req(&self, payload: &Bytes, headers: &HeaderMap) -> Outcome<GrantRequest>;

    /// Checks a continuation request against its interaction.
    fn validate_cont_req(
        &self,
        model: &interaction::Model,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<()>;
    /// Checks a grant modification (`PATCH` on the continuation URI) and parses it.
    fn validate_modify_req(
        &self,
        model: &interaction::Model,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<ModifyRequest>;
    /// Answer that closes the interaction, sent to the peer's callback.
    async fn finish_interaction(
        &self,
        model: &interaction::Model,
        verification_result: Outcome<()>,
    ) -> Outcome<InteractionFinishResponse>;

    fn issue_token(&self, grant: &mut grant::Model, now: DateTime<Utc>) -> IssuedToken;
    fn rotate_token(
        &self,
        grant: &grant::Model,
        now: DateTime<Utc>,
    ) -> Outcome<(FinalRotation, IssuedToken)>;
    fn validate_managing_req(
        &self,
        grant: &grant::Model,
        interaction: &interaction::Model,
        method: &str,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<()>;
}
