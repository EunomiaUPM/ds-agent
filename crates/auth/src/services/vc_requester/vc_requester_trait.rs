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

use crate::types::ReachAuthority;
use async_trait::async_trait;
use ymir_core::entities::{participant, participant_relation};
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;
use ymir_gnap::entities::{sent_grant, sent_interaction};
use ymir_gnap::grant_request::interact::InteractStart;
use ymir_gnap::grant_response::{CredentialAnswer, GrantResponse};
use ymir_oid4vc::entities::sent_verification;

/// Client side of GNAP towards an authority: building, sending and reading credential requests.
#[mockall::automock]
#[async_trait]
pub trait VcRequesterTrait: Send + Sync + 'static {
    fn build_grant_plan(&self, user_info: &UserInfo, payload: ReachAuthority) -> sent_grant::Plan;
    /// Interaction started the way the request asks, such as a redirect.
    fn build_interaction_plan(&self, id: &str, start: InteractStart) -> sent_interaction::Plan;
    /// Presentation the authority asks for at `uri`.
    fn build_verification_plan(&self, uri: &str, id: &str) -> Outcome<sent_verification::Plan>;
    /// Participant record of the authority once the credential is issued.
    fn build_authority_plan(&self, grant: &sent_grant::Model) -> participant::Plan;
    /// Relation of the user who requested the credential with the authority, under the role and
    /// visibility the grant was sent with.
    fn build_auth_relation(&self, grant: &sent_grant::Model) -> participant_relation::Model;
    async fn send_grant_req(
        &self,
        grant: &sent_grant::Model,
        interaction: &sent_interaction::Model,
    ) -> Outcome<GrantResponse>;
    /// Updates grant and interaction from the authority's answer and says what to do next.
    fn manage_grant_resp(
        &self,
        response: GrantResponse,
        grant: &mut sent_grant::Model,
        interaction: &mut sent_interaction::Model,
    ) -> Outcome<CredentialAnswer>;
}
