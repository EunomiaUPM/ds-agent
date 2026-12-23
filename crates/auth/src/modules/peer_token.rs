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
use chrono::{DateTime, Duration, Utc};
use common_access::facades::auth::grants::PeerToken;
use common_web::well_known::rpc::rpc::listed_dsp_base;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::{UserInfo, UserTrait, Visibility};
use ymir_gnap::entities::sent_grant;
use ymir_gnap::grant_request::access::{AccessNeed, ResourceAccess};
use ymir_gnap::grant_response::RotationAnswer;
use ymir_gnap::GrantStatus;
use ymir_oid4vc::entities::sent_verification;
use ymir_oid4vc::verification::VerificationStatus;

use super::PeerConnectorModule;
use crate::services::events::types::GrantChange;
use crate::types::{ReachProvider, EXPIRY_MARGIN_SECS, PENDING_GRANT_TTL_SECS};

/// The tokens this connector holds towards peers, as the other agents ask for them: kept fresh
/// (rotated, renewed) and widened when a need is not covered, over the grants with each peer.
#[async_trait]
pub trait PeerTokenModule: PeerConnectorModule + Send + Sync + 'static {
    /// The token `user` presents to `participant_id`: the one of its own latest approved grant
    /// with that peer, even if a colleague has another. Without one, a grant is requested on the
    /// user's behalf and the answer is `Pending` until it completes.
    ///
    /// A token about to expire is rotated, and a grant about to reach its lifetime is renewed with
    /// a new grant request.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn peer_token(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        let active = self
            .repo()
            .sent_grant()
            .get_active_access(user.id(), participant_id)
            .await?;
        if let Some(grant) = active {
            if !self.covers(&grant.id, need).await? {
                return self.widen_access(grant, need).await;
            }
        }
        match self.current_token(user, participant_id).await? {
            Some(token) => Ok(PeerToken::Ready(token)),
            None => {
                self.obtain_access(user, participant_id, need, requested)
                    .await
            }
        }
    }

    /// How the grant that `peer_token` left pending goes: its token once approved, or a forbidden
    /// error once it ends without access. It never requests another grant, so polling it does not
    /// ask again what the peer refused; it only widens the grant if it came without `need`.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn pending_peer_token(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
    ) -> Outcome<PeerToken> {
        if let Some(grant) = self.usable_access(user, participant_id).await? {
            if self.covers(&grant.id, need).await? {
                return Ok(grant
                    .final_token
                    .map_or(PeerToken::Pending, PeerToken::Ready));
            }
            let latest = self.latest_verification(&grant.id).await;
            return match latest.filter(not_presented) {
                Some(refused) => Err(access_refused(participant_id, Some(refused))),
                None => self.widen_access(grant, need).await,
            };
        }

        let processing_since = Utc::now() - Duration::seconds(EXPIRY_MARGIN_SECS);
        let open = self
            .repo()
            .sent_grant()
            .has_open_access(user.id(), participant_id, processing_since)
            .await?;
        // The peer may have approved it between both reads: the next poll takes its token.
        if open || self.usable_access(user, participant_id).await?.is_some() {
            return Ok(PeerToken::Pending);
        }
        Err(access_refused(participant_id, None))
    }

    /// The token `user` holds towards `participant_id`, if its grant already covers `need`.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn held_peer_token(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
    ) -> Outcome<Option<String>> {
        let active = self
            .repo()
            .sent_grant()
            .get_active_access(user.id(), participant_id)
            .await?;
        match active {
            Some(grant) if self.covers(&grant.id, need).await? => {
                self.current_token(user, participant_id).await
            }
            _ => Ok(None),
        }
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn refresh_peer_token(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        let active = self
            .repo()
            .sent_grant()
            .get_active_access(user.id(), participant_id)
            .await?;
        if let Some(grant) = active {
            self.finalize_sent(grant).await?;
        }
        self.obtain_access(user, participant_id, need, requested)
            .await
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn current_token(
        &self,
        user: &UserInfo,
        participant_id: &str,
    ) -> Outcome<Option<String>> {
        let Some(grant) = self
            .repo()
            .sent_grant()
            .get_active_access(user.id(), participant_id)
            .await?
        else {
            return Ok(None);
        };

        let now = Utc::now();
        let margin = Duration::seconds(EXPIRY_MARGIN_SECS);
        let grant_ending = expires_within(grant.managing_expires_at, margin, now);
        let token_ending = expires_within(grant.final_expires_at, margin, now);

        if grant_ending || (grant.managing_uri.is_none() && token_ending) {
            return self.renew_access(user, participant_id, grant, now).await;
        }
        if token_ending {
            return self.rotate_access(user, participant_id, grant, now).await;
        }
        Ok(grant.final_token)
    }

    /// Asks the peer of approved grant `id` for `dataset`, or for its catalog without one; whether
    /// a presentation is now pending.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn request_access(
        &self,
        user: &UserInfo,
        id: &str,
        dataset: Option<&str>,
    ) -> Outcome<bool> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_reaches(&grant.user_id, &grant.role, id)?;
        if grant.status != GrantStatus::Approved {
            return Err(Errors::missing_resource(id, "no approved grant"));
        }
        let known = self.repo().participant().get_all(None, None).await?;
        let base = match listed_dsp_base(&known, &grant.participant_id).await {
            Some(base) => base,
            None => {
                self.peer_connector()
                    .discover_dsp_base(&grant.grant_endpoint)
                    .await
            }
        };
        let need = match dataset {
            Some(id) => AccessNeed::Dataset {
                base,
                id: id.to_string(),
            },
            None => AccessNeed::Catalog { base },
        };
        if self.covers(id, &need).await? {
            return Ok(false);
        }
        Ok(self.widen_access(grant, &need).await? == PeerToken::Pending)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn rotate_access(
        &self,
        user: &UserInfo,
        participant_id: &str,
        grant: sent_grant::Model,
        now: DateTime<Utc>,
    ) -> Outcome<Option<String>> {
        let usable = is_valid_at(grant.final_expires_at, now);
        let mut rotated = grant.clone();
        let rotation = match self.peer_connector().send_rotation_req(&grant).await {
            Ok(response) => self
                .peer_connector()
                .apply_rotation_resp(response, &mut rotated),
            Err(e) => Err(e),
        };

        match rotation {
            Ok(RotationAnswer::Rotated(_)) => {
                let rotated = self.repo().sent_grant().update(rotated).await?;
                self.peer_event(&rotated, GrantChange::Rotated).await;
                Ok(rotated.final_token)
            }
            Ok(RotationAnswer::Refused) => {
                let current = self.repo().sent_grant().get_by_id(&grant.id).await?;
                if current.status == GrantStatus::Approved
                    && current.final_token != grant.final_token
                {
                    return Ok(current.final_token);
                }
                self.renew_access(user, participant_id, grant, now).await
            }
            Err(e) if usable => {
                e.log();
                Ok(grant.final_token)
            }
            Err(e) => Err(e),
        }
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn renew_access(
        &self,
        user: &UserInfo,
        participant_id: &str,
        grant: sent_grant::Model,
        now: DateTime<Utc>,
    ) -> Outcome<Option<String>> {
        let processing_since = now - Duration::seconds(EXPIRY_MARGIN_SECS);
        let open = self
            .repo()
            .sent_grant()
            .has_open_access(user.id(), participant_id, processing_since)
            .await?;
        if !open {
            match self.renew_grant(user, &grant).await {
                Ok(()) => self.peer_event(&grant, GrantChange::Renewing).await,
                Err(e) => e.log(),
            }
        }

        let latest = self
            .repo()
            .sent_grant()
            .get_active_access(user.id(), participant_id)
            .await?;
        if let Some(latest) = latest {
            if latest.id != grant.id && is_valid_at(latest.final_expires_at, now) {
                return Ok(latest.final_token);
            }
        }
        if is_valid_at(grant.final_expires_at, now) {
            return Ok(grant.final_token);
        }
        Ok(None)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn obtain_access(
        &self,
        user: &UserInfo,
        participant_id: &str,
        need: &AccessNeed,
        requested: bool,
    ) -> Outcome<PeerToken> {
        let processing_since = Utc::now() - Duration::seconds(EXPIRY_MARGIN_SECS);
        let open = self
            .repo()
            .sent_grant()
            .has_open_access(user.id(), participant_id, processing_since)
            .await?;
        if open {
            return Ok(PeerToken::Pending);
        }

        let participant = self
            .repo()
            .participant()
            .get_by_id(participant_id)
            .await
            .map_err(|e| Errors::missing_resource(participant_id, "unknown peer").with_source(e))?;
        let url = self
            .peer_connector()
            .discover_gate(&participant.base_url)
            .await?;
        let payload = ReachProvider {
            id: participant.participant_id,
            nick: participant.participant_nick,
            url,
            access: need.to_request(),
            visibility: Visibility::Private,
            auto: true,
            requested,
        };
        let id = self
            .req_peer_connection(user, payload)
            .await
            .map_err(untrusted_as_refused)?;
        self.settle_access(&id, need).await
    }

    /// How the automatic grant `id`, just requested, ended. The peer pushes its callback before it
    /// answers the presentation, so by now the grant is usually approved or refused.
    ///
    /// One whose presentation failed is finalized: nothing can complete it, and while it stays open
    /// no other is requested.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn settle_access(&self, id: &str, need: &AccessNeed) -> Outcome<PeerToken> {
        let grant = self.repo().sent_grant().get_by_id(id).await?;
        let peer = grant.participant_id.clone();
        match grant.status {
            GrantStatus::Approved if self.covers(id, need).await? => Ok(grant
                .final_token
                .map_or(PeerToken::Pending, PeerToken::Ready)),
            GrantStatus::Approved | GrantStatus::Finalized => {
                Err(access_refused(&peer, self.latest_verification(id).await))
            }
            GrantStatus::Pending | GrantStatus::Processing => {
                match self.latest_verification(id).await.filter(not_presented) {
                    Some(failed) => {
                        let grant = self.finalize_sent(grant).await?;
                        self.peer_event(&grant, GrantChange::Finalized).await;
                        Err(access_refused(&peer, Some(failed)))
                    }
                    None => Ok(PeerToken::Pending),
                }
            }
        }
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn renew_grant(&self, user: &UserInfo, grant: &sent_grant::Model) -> Outcome<()> {
        let resource_req = self.repo().resource_req().get_by_id(&grant.id).await?;
        let payload = ReachProvider {
            id: grant.participant_id.clone(),
            nick: grant.participant_nick.clone(),
            url: grant.grant_endpoint.clone(),
            access: resource_req.granted.unwrap_or(resource_req.access),
            visibility: grant.visibility.clone(),
            auto: grant.auto,
            requested: grant.requested,
        };
        self.req_peer_connection(user, payload).await.map(|_| ())
    }

    /// `user`'s approved grant with `participant_id`, if its token has not expired.
    async fn usable_access(
        &self,
        user: &UserInfo,
        participant_id: &str,
    ) -> Outcome<Option<sent_grant::Model>> {
        let active = self
            .repo()
            .sent_grant()
            .get_active_access(user.id(), participant_id)
            .await?;
        Ok(active.filter(|grant| is_valid_at(grant.final_expires_at, Utc::now())))
    }

    /// The last presentation the peer asked for in grant `id`, if it asked for any.
    async fn latest_verification(&self, id: &str) -> Option<sent_verification::Model> {
        self.repo()
            .sent_verification()
            .get_latest_by_grant(id)
            .await
            .ok()
    }

    /// Whether what grant `id` was granted covers `need`.
    async fn covers(&self, id: &str, need: &AccessNeed) -> Outcome<bool> {
        let granted = self.repo().resource_req().get_by_id(id).await?.granted;
        Ok(need.covered_by(granted.as_deref().unwrap_or_default()))
    }

    /// Widens an approved grant to `need` (`PATCH`), unless a widening is still pending. A grant
    /// left without `need` is a forbidden error: its token does not serve for it.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn widen_access(
        &self,
        grant: sent_grant::Model,
        need: &AccessNeed,
    ) -> Outcome<PeerToken> {
        let since = Utc::now() - Duration::seconds(PENDING_GRANT_TTL_SECS);
        let widening = self
            .latest_verification(&grant.id)
            .await
            .is_some_and(|v| v.status == VerificationStatus::Pending && v.created_at > since);
        if !widening {
            self.modify_access(grant.clone(), need.to_request())
                .await
                .map_err(untrusted_as_refused)?;
        }
        let grant = self.repo().sent_grant().get_by_id(&grant.id).await?;
        if self.covers(&grant.id, need).await? {
            return Ok(grant
                .final_token
                .map_or(PeerToken::Pending, PeerToken::Ready));
        }
        let latest = self.latest_verification(&grant.id).await;
        let presenting = latest
            .as_ref()
            .is_some_and(|v| v.status == VerificationStatus::Pending);
        if presenting || grant.status == GrantStatus::Processing {
            return Ok(PeerToken::Pending);
        }
        Err(access_refused(&grant.participant_id, latest))
    }

    /// Asks the peer for what grant `grant` has plus `more`, and follows its answer.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn modify_access(
        &self,
        grant: sent_grant::Model,
        more: Vec<ResourceAccess>,
    ) -> Outcome<()> {
        let previous = self
            .repo()
            .sent_interaction()
            .get_latest_by_grant(&grant.id)
            .await?;
        let mut resource_req = self.repo().resource_req().get_by_id(&grant.id).await?;
        let mut access = resource_req
            .granted
            .clone()
            .unwrap_or(resource_req.access.clone());
        for item in more {
            if !access.contains(&item) {
                access.push(item);
            }
        }
        resource_req.access = access;
        let resource_req = self.repo().resource_req().update(resource_req).await?;

        let round = self.peer_connector().build_interaction_plan(&grant.id);
        let round = self.repo().sent_interaction().create(round).await?;
        self.peer_event(&grant, GrantChange::Modifying).await;
        let grant_resp = self
            .peer_connector()
            .send_modify_req(&previous, &round, &resource_req)
            .await?;
        self.manage_what_resp(grant_resp, grant, round).await
    }
}

/// Whether `at` falls within `margin` of `now`; never without one.
fn expires_within(at: Option<DateTime<Utc>>, margin: Duration, now: DateTime<Utc>) -> bool {
    match at {
        Some(at) => at - margin <= now,
        None => false,
    }
}

/// Whether a token expiring at `at` still works at `now`; always without an expiry.
fn is_valid_at(at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> bool {
    match at {
        Some(at) => at > now,
        None => true,
    }
}

/// Whether `verification` ended without the peer accepting what it asked for.
fn not_presented(verification: &sent_verification::Model) -> bool {
    matches!(
        verification.status,
        VerificationStatus::Failed | VerificationStatus::Refused | VerificationStatus::Expired
    )
}

/// A request that is not the peer's gives no access either, so its error is a refusal too.
fn untrusted_as_refused(error: Errors) -> Errors {
    match error {
        Errors::SecurityError { .. } => {
            Errors::forbidden(error.reason().to_string()).with_source(error)
        }
        error => error,
    }
}

/// The error for access `participant_id` did not give, with the reason of its `last` presentation.
fn access_refused(participant_id: &str, last: Option<sent_verification::Model>) -> Errors {
    match last.and_then(|verification| verification.reason) {
        Some(reason) => Errors::forbidden(format!(
            "{participant_id} did not grant the access: {reason}"
        )),
        None => Errors::forbidden(format!("{participant_id} did not grant the access")),
    }
}
