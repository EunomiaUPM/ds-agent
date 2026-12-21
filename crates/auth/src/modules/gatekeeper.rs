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
use chrono::{DateTime, Duration, Utc};
use common::registered_dataset;
use events::EventActor;
use serde_json::{json, Value};
use ymir_core::errors::Errors;
use ymir_core::errors::Outcome;
use ymir_core::types::access::{RolePath, RoleTrait, UserInfo};
use ymir_core::utils::{create_opaque_token, require_field};
use ymir_crypto::jwt::Jwt;
use ymir_data::paginated_spec::{Cursor, Page, Paginated, Sort};
use ymir_data::repo::traits::received::RecvGrantFilter;
use ymir_data::ListSort;
use ymir_gnap::access_token::BoundToken;
use ymir_gnap::entities::resource_req;
use ymir_gnap::entities::{received_grant, received_interaction};
use ymir_gnap::grant_request::access::{dsp_base, location_matches, AccessType, ResourceAccess};
use ymir_gnap::grant_request::GrantKind;
use ymir_gnap::grant_response::{Continuation, ErrorCode, ErrorResponse, GrantResponse};
use ymir_gnap::GrantStatus;
use ymir_oid4vc::verification::VerificationStatus;
use ymir_vc::types::{VcRequirement, VcType};
use ymir_vc::vcs::VcClaimsExt;
use ymir_vc::vcs::VcPayload;
use ymir_verifier::HasVerifier;

use super::dataset_registry::sees_dataset;
use super::{
    holder_plan, holder_relation, DatasetRegistryModule, GateTokenModule, ParticipantRecordModule,
};
use crate::errors::GrantErrors;
use crate::services::events::types::GrantChange;
use crate::services::{HasEvents, HasGateKeeper, HasRepo};
use crate::types::PENDING_GRANT_TTL_SECS;

/// Answering GNAP grant requests from peers: each one is verified with an OID4VP presentation.
///
/// A received grant has no author, only the role that handles it and its visibility: users of
/// that role or above handle it, and anyone sees it if it is public.
#[async_trait]
pub trait GateKeeperModule:
    GateTokenModule
    + DatasetRegistryModule
    + ParticipantRecordModule
    + HasGateKeeper
    + HasVerifier
    + HasRepo
    + HasEvents
    + Send
    + Sync
    + 'static
{
    // ==========================================================================================
    // Received grants: queries
    // ==========================================================================================

    /// Page of the received grants `user` sees.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filter: &RecvGrantFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<received_grant::Model>> {
        let list_page = page.list_page(sort)?;
        let also_visible = self
            .repo()
            .registered_dataset()
            .grants_seen_by(user)
            .await?;
        let list_filter = filter.list_filter(user, GrantKind::AccessToken, also_visible);
        let listed = self
            .repo()
            .recv_grant()
            .find_page(&list_filter, &list_page)
            .await?;
        let sort_field = list_page.sort;
        Ok(Paginated::from_page(
            listed.items,
            &page.clamped(),
            Some(listed.total),
            |last| {
                let ts = match sort_field {
                    ListSort::Created => last.created_at,
                    ListSort::Updated => last.ended_at.unwrap_or(last.created_at),
                };
                Cursor::encode(&ts, &last.id)
            },
        ))
    }

    /// The received grant `id` if `user` sees it, by its role or because it grants a dataset
    /// `user` sees; missing-resource error otherwise.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_by_id(&self, user: &UserInfo, id: &str) -> Outcome<received_grant::Model> {
        let grant = self.repo().recv_grant().get_by_id(id).await?;
        let seen = user.ensure_sees_team(&grant.role, &grant.visibility, id);
        if seen.is_err() {
            let granted = self.repo().resource_req().get_by_id(id).await?.granted;
            let datasets = self
                .granted_datasets(granted.as_deref().unwrap_or_default())
                .await?;
            if !datasets.iter().any(|d| sees_dataset(user, d)) {
                seen?;
            }
        }
        Ok(grant)
    }

    /// The received grant with its resource request, interaction and verification, if `user`
    /// sees the grant; of what it grants, only the registered datasets `user` sees.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_by_id_with_details(&self, user: &UserInfo, id: &str) -> Outcome<Value> {
        let grant = self.get_by_id(user, id).await?;
        let mut resource_req = self.repo().resource_req().get_by_id(id).await?;
        if let Some(granted) = resource_req.granted.take() {
            let hidden: Vec<String> = self
                .granted_datasets(&granted)
                .await?
                .into_iter()
                .filter(|d| !sees_dataset(user, d))
                .map(|d| d.id)
                .collect();
            resource_req.granted = Some(
                granted
                    .into_iter()
                    .filter(|e| e.identifier.as_ref().is_none_or(|id| !hidden.contains(id)))
                    .collect(),
            );
        }
        let handles = user.handles(&grant.role);
        let interaction = if handles {
            self.repo()
                .recv_interaction()
                .get_latest_by_grant(id)
                .await
                .ok()
        } else {
            None
        };
        let verifications = if handles {
            self.repo().recv_verification().get_all_by_grant(id).await?
        } else {
            Vec::new()
        };
        Ok(json!({
            "grant": grant,
            "resource_req": resource_req,
            "interaction": interaction,
            "verifications": verifications,
        }))
    }

    // ==========================================================================================
    // Flow entry points, called by the routers (peers, authenticated by GNAP)
    // ==========================================================================================

    /// Starts a grant and answers with the verification URI; failures become a GNAP error body.
    #[tracing::instrument(level = "info", skip_all)]
    async fn manage_grant_req(&self, payload: Bytes, headers: HeaderMap) -> GrantResponse {
        self.inner_manage_grant_req(payload, headers)
            .await
            .unwrap_or_else(|e| {
                e.log();
                let code = ErrorCode::from(&e);
                GrantResponse::Error(ErrorResponse::from(code))
            })
    }

    /// Continues a verified grant and issues the peer's access token; failures become a GNAP
    /// error body.
    #[tracing::instrument(level = "info", skip_all)]
    async fn manage_continue_req(
        &self,
        id: &str,
        payload: Bytes,
        headers: HeaderMap,
    ) -> GrantResponse {
        self.inner_manage_continue_req(id, payload, headers)
            .await
            .unwrap_or_else(|e| {
                e.log();
                let code = ErrorCode::from(&e);
                GrantResponse::Error(ErrorResponse::from(code))
            })
    }

    /// Modifies an approved grant (`PATCH`); failures become a GNAP error body.
    #[tracing::instrument(level = "info", skip_all)]
    async fn manage_modify_req(
        &self,
        id: &str,
        payload: Bytes,
        headers: HeaderMap,
    ) -> GrantResponse {
        self.inner_manage_modify_req(id, payload, headers)
            .await
            .unwrap_or_else(|e| {
                e.log();
                let code = ErrorCode::from(&e);
                GrantResponse::Error(ErrorResponse::from(code))
            })
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn sweep_expired(&self, now: DateTime<Utc>) -> Outcome<u64> {
        let expired = self.repo().recv_grant().finalize_expired(now).await?;
        let stale = self
            .repo()
            .recv_grant()
            .finalize_stale_pending(now - Duration::seconds(PENDING_GRANT_TTL_SECS), now)
            .await?;
        self.repo()
            .recv_verification()
            .expire_stale_pending(now - Duration::seconds(PENDING_GRANT_TTL_SECS), now)
            .await?;
        Ok(expired + stale)
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn disconnect(&self, user: &UserInfo, id: &str) -> Outcome<()> {
        let grant = self.repo().recv_grant().get_by_id(id).await?;
        user.ensure_handles(&grant.role, id)?;
        if grant.status == GrantStatus::Approved {
            let actor = Some(EventActor::human(user));
            self.close_grant(grant, GrantChange::Revoked, actor).await?;
        }
        Ok(())
    }

    // ==========================================================================================
    // Internal steps of the flow
    // ==========================================================================================

    /// Validates the request and stores the grant, its interaction, resource request and
    /// verification. The grant's role and visibility would come from rules on what the peer asks
    /// for; until those exist, the root handles it and it is public.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn inner_manage_grant_req(
        &self,
        payload: Bytes,
        headers: HeaderMap,
    ) -> Outcome<GrantResponse> {
        let grant_request = self.gatekeeper().validate_grant_req(&payload, &headers)?;

        let grant = self.gatekeeper().build_grant_plan(
            None,
            None,
            grant_request.client.class_id.clone(),
        )?;
        let interaction = self.gatekeeper().build_interaction_plan(
            &grant.id,
            grant_request.client,
            grant_request.interact,
        )?;
        let resource_req = self
            .gatekeeper()
            .build_resource_req_plan(&grant.id, grant_request.kind)?;

        let vcs = self.required_vcs(&resource_req.access).await?;
        let grant = self.repo().recv_grant().create(grant).await?;
        let interaction = self.repo().recv_interaction().create(interaction).await?;
        self.repo().resource_req().create(resource_req).await?;

        let verification = self.verifier().build_vp_plan(&grant.id, &vcs)?;
        let verification = self.repo().recv_verification().create(verification).await?;
        let uri = self
            .verifier()
            .generate_verification_uri(&verification)
            .await?;
        self.events()
            .recv_grant_change(&grant, GrantChange::Requested, None)
            .await;
        Ok(interaction.pending_response(uri))
    }

    /// Checks the continuation against its interaction (the peer proves its key) and, with the
    /// presentation verified, approves the grant (or its modification) with a new token. On the
    /// first approval stores the peer (if new; an existing one is left as it is), the private
    /// relation of the verification with it, and which peer the grant belongs to.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn inner_manage_continue_req(
        &self,
        id: &str,
        payload: Bytes,
        headers: HeaderMap,
    ) -> Outcome<GrantResponse> {
        let interaction = self
            .repo()
            .recv_interaction()
            .get_by_continuation_id(id)
            .await?;
        self.gatekeeper()
            .validate_cont_req(&interaction, &payload, &headers)?;

        let mut grant = self
            .repo()
            .recv_grant()
            .get_by_id(&interaction.grant_id)
            .await?;
        let verification = self
            .repo()
            .recv_verification()
            .get_latest_by_grant(&grant.id)
            .await?;
        if verification.status != VerificationStatus::Verified {
            return Err(Errors::security("The presentation is not verified"));
        }
        let holder = require_field(verification.holder.as_ref(), "holder")?.to_string();
        let first = match grant.status {
            GrantStatus::Pending => true,
            GrantStatus::Approved if grant.participant_id.as_deref() == Some(holder.as_str()) => {
                false
            }
            _ => return Err(Errors::security("The grant cannot be continued")),
        };
        let resource_req = self.grant_requested(&mut grant).await?;

        let now = Utc::now();
        let change = match first {
            true => GrantChange::Approved,
            false => GrantChange::Modified,
        };
        let issued = if first {
            let participant =
                holder_plan(&holder, &grant.participant_nick, &interaction.callback_uri);
            self.record_participant(participant, holder_relation(&grant.role, &holder))
                .await?;

            let issued = self.gate_token().issue_token(&mut grant, now);
            grant.participant_id = Some(holder);
            grant.status = GrantStatus::Approved;
            issued
        } else {
            self.reissue_token(&mut grant, now)?
        };
        let grant = self.repo().recv_grant().update(grant).await?;
        self.token_cache().invalidate_grant(&grant.id);
        self.events().recv_grant_change(&grant, change, None).await;

        let r#continue = self.rotate_continuation(interaction).await?;
        Ok(GrantResponse::token_issued(
            resource_req.access_token(issued.final_token),
            issued.final_expires_in,
            issued.manage,
            Some(r#continue),
        ))
    }

    /// New access for an approved grant: a token at once, or a presentation if more is needed.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn inner_manage_modify_req(
        &self,
        id: &str,
        payload: Bytes,
        headers: HeaderMap,
    ) -> Outcome<GrantResponse> {
        let interaction = self
            .repo()
            .recv_interaction()
            .get_by_continuation_id(id)
            .await?;
        let modify = self
            .gatekeeper()
            .validate_modify_req(&interaction, &payload, &headers)?;

        let mut grant = self
            .repo()
            .recv_grant()
            .get_by_id(&interaction.grant_id)
            .await?;
        if grant.status != GrantStatus::Approved {
            return Err(Errors::security("Only an approved grant can be modified"));
        }

        let required = self.required_vcs(&modify.access_token.access).await?;
        let missing = self.missing_credentials(&grant.id, required).await?;
        let covered = missing.is_empty();
        if !covered && modify.interact.is_none() {
            return Err(Errors::interact_required(&grant.id));
        }

        let mut resource_req = self.repo().resource_req().get_by_id(&grant.id).await?;
        resource_req.access = modify.access_token.access;
        resource_req.flags = modify.access_token.flags;
        if modify.access_token.label.is_some() {
            resource_req.label = modify.access_token.label;
        }
        self.repo().resource_req().update(resource_req).await?;

        if !covered {
            let round = self
                .gatekeeper()
                .build_round_plan(&interaction, modify.interact)?;
            let round = self.repo().recv_interaction().create(round).await?;
            let verification = self.verifier().build_vp_plan(&grant.id, &missing)?;
            let verification = self.repo().recv_verification().create(verification).await?;
            let uri = self
                .verifier()
                .generate_verification_uri(&verification)
                .await?;
            self.events()
                .recv_grant_change(&grant, GrantChange::Modifying, None)
                .await;
            return Ok(round.pending_response(uri));
        }

        let resource_req = self.grant_requested(&mut grant).await?;
        let issued = self.reissue_token(&mut grant, Utc::now())?;
        let grant = self.repo().recv_grant().update(grant).await?;
        self.token_cache().invalidate_grant(&grant.id);
        self.events()
            .recv_grant_change(&grant, GrantChange::Modified, None)
            .await;
        let r#continue = self.rotate_continuation(interaction).await?;
        Ok(GrantResponse::token_issued(
            resource_req.access_token(issued.final_token),
            issued.final_expires_in,
            issued.manage,
            Some(r#continue),
        ))
    }

    /// Grants what the verified credentials cover now (GNAP4DS 3.3), so a dataset published later
    /// needs a `PATCH`. A `dataset` by `locations` becomes the `catalog` of each location and one
    /// `dataset` per covered one registered there, and the grant passes to the longest role they
    /// all hang from; a `dataset` by id, if registered and covered; the rest as asked.
    async fn grant_requested(
        &self,
        grant: &mut received_grant::Model,
    ) -> Outcome<resource_req::Model> {
        let mut resource_req = self.repo().resource_req().get_by_id(&grant.id).await?;
        let shown = self.shown_credentials(&grant.id).await?;
        let covers =
            |d: &registered_dataset::Model| d.requirements.iter().all(|vc| shown.contains(vc));
        let is_dataset = |e: &ResourceAccess| e.r#type == AccessType::Dataset;
        let locations: Vec<String> = resource_req
            .access
            .iter()
            .filter(|e| is_dataset(e) && e.identifier.is_none())
            .flat_map(|e| e.locations.clone().unwrap_or_default())
            .collect();
        let ids: Vec<String> = resource_req
            .access
            .iter()
            .filter(|e| is_dataset(e))
            .filter_map(|e| e.identifier.clone())
            .collect();

        let registry = self.repo().registered_dataset();
        let under = |d: &registered_dataset::Model| {
            locations.iter().any(|l| location_matches(&d.location, l))
        };
        let by_location: Vec<_> = match locations.is_empty() {
            true => Vec::new(),
            false => registry
                .get_all()
                .await?
                .into_iter()
                .filter(|d| under(d) && covers(d))
                .collect(),
        };
        let by_id: Vec<_> = match ids.is_empty() {
            true => Vec::new(),
            false => registry
                .get_by_ids(&ids)
                .await?
                .into_iter()
                .filter(covers)
                .collect(),
        };
        if !by_location.is_empty() {
            let roles: Vec<RolePath> = by_location.iter().map(|d| d.owner_role.clone()).collect();
            grant.role = common_root(&roles);
        }

        let mut granted: Vec<ResourceAccess> = Vec::new();
        let elements = resource_req
            .access
            .iter()
            .filter(|e| !is_dataset(e))
            .cloned()
            .chain(
                locations
                    .iter()
                    .map(|l| ResourceAccess::catalog(dsp_base(l))),
            )
            .chain(
                by_location
                    .iter()
                    .chain(&by_id)
                    .map(|d| ResourceAccess::dataset(d.id.clone())),
            );
        for element in elements {
            if !granted.contains(&element) {
                granted.push(element);
            }
        }
        resource_req.granted = Some(granted);
        self.repo().resource_req().update(resource_req).await
    }

    /// The credentials the grant's verified presentations have shown: what each asked for and, of
    /// alternatives, the option presented.
    async fn shown_credentials(&self, grant_id: &str) -> Outcome<Vec<VcType>> {
        let verifications = self
            .repo()
            .recv_verification()
            .get_all_by_grant(grant_id)
            .await?;
        let mut shown = Vec::new();
        for v in verifications
            .into_iter()
            .filter(|v| v.status == VerificationStatus::Verified)
        {
            let presented = presented_types(&v.vcs)?;
            for wanted in &v.vc_type {
                match wanted.single() {
                    Some(vc_type) => shown.push(vc_type.clone()),
                    None => shown.extend(wanted.met_by(&presented).unwrap_or_default()),
                }
            }
        }
        Ok(shown)
    }

    /// Of `required`, the credentials no verified presentation of the grant has shown.
    async fn missing_credentials(
        &self,
        grant_id: &str,
        required: Vec<VcRequirement>,
    ) -> Outcome<Vec<VcRequirement>> {
        let shown = self.shown_credentials(grant_id).await?;
        Ok(required
            .into_iter()
            .filter(|wanted| !wanted.is_met_by(&shown))
            .collect())
    }

    /// New continuation token; the old interaction reference stops working.
    async fn rotate_continuation(
        &self,
        mut interaction: received_interaction::Model,
    ) -> Outcome<Continuation> {
        interaction.continuation_token = create_opaque_token();
        interaction.interact_ref = create_opaque_token();
        let interaction = self.repo().recv_interaction().update(interaction).await?;
        Ok(Continuation {
            uri: interaction.continuation_endpoint,
            wait: None,
            access_token: BoundToken::new(interaction.continuation_token),
        })
    }
}

/// The longest role path every one of `roles` is or hangs from; the root when they share none.
fn common_root(roles: &[RolePath]) -> RolePath {
    let segments = |role: &RolePath| {
        role.as_str()
            .split('/')
            .skip(1)
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let Some((first, rest)) = roles.split_first() else {
        return RolePath::root();
    };
    let mut common = segments(first);
    for role in rest {
        let shared = common
            .iter()
            .zip(segments(role))
            .take_while(|(a, b)| **a == *b)
            .count();
        common.truncate(shared);
    }
    format!("/{}", common.join("/"))
        .parse()
        .unwrap_or_else(|_| RolePath::root())
}

/// The types of presented credentials, already verified.
fn presented_types(vcs: &[String]) -> Outcome<Vec<VcType>> {
    let mut types = Vec::new();
    for vc in vcs {
        let jwt = Jwt::<VcPayload>::parse(vc)?;
        types.extend(jwt.unverified_claims().vc_doc().r#type.iter().map(|t| {
            let Ok(t) = t.parse::<VcType>();
            t
        }));
    }
    Ok(types)
}
