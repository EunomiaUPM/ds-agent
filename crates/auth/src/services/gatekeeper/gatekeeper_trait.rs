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
use ymir_core::errors::Outcome;
use ymir_core::types::access::RolePath;
use ymir_core::types::access::Visibility;
use ymir_gnap::continuation::ModifyRequest;
use ymir_gnap::entities::resource_req;
use ymir_gnap::entities::{received_grant, received_interaction};
use ymir_gnap::finish::InteractionFinishResponse;
use ymir_gnap::grant_request::client::Client;
use ymir_gnap::grant_request::interact::InteractRequest;
use ymir_gnap::grant_request::{GrantRequest, GrantRequestKind};
use ymir_vc::types::{VcRequirement, VcType};

/// Gatekeeper side of GNAP: building and checking what peers send.
#[mockall::automock]
#[async_trait]
pub trait GateKeeperTrait: Send + Sync + 'static {
    /// The credentials asked of every peer (the base), followed by `extras` not already in it.
    fn required_vcs(&self, extras: &[VcType]) -> Vec<VcRequirement>;
    /// New received grant; its nick is the `display.name` the peer's `client` gives, and the rest
    /// of the client goes to its extra fields. Without a `role` the root handles it, and without a
    /// `visibility` it is public: once stored, a grant always has both.
    fn build_grant_plan(
        &self,
        role: Option<RolePath>,
        visibility: Option<Visibility>,
        client: &Client,
    ) -> Outcome<received_grant::Plan>;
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
    ) -> Outcome<received_interaction::Plan>;
    /// New interaction of a grant being modified, with its key and continuation URI.
    fn build_round_plan(
        &self,
        previous: &received_interaction::Model,
        interact: Option<InteractRequest>,
    ) -> Outcome<received_interaction::Plan>;
    /// Parses a grant request; only HTTP signature key proofs are accepted.
    fn validate_grant_req(&self, payload: &Bytes, headers: &HeaderMap) -> Outcome<GrantRequest>;

    /// Checks a continuation request against its interaction.
    fn validate_cont_req(
        &self,
        model: &received_interaction::Model,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<()>;
    /// Checks a grant modification (`PATCH` on the continuation URI) and parses it.
    fn validate_modify_req(
        &self,
        model: &received_interaction::Model,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<ModifyRequest>;
    /// Answer that closes the interaction, sent to the peer's callback.
    async fn finish_interaction(
        &self,
        model: &received_interaction::Model,
        verification_result: Outcome<()>,
    ) -> Outcome<InteractionFinishResponse>;
}
