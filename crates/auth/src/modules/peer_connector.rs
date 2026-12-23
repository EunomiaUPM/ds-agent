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
use common_web::well_known::rpc::rpc::listed_dsp_base;
use serde_json::{json, Value};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::{UserInfo, UserTrait};
use ymir_data::paginated_spec::{Cursor, Page, Paginated, Sort};
use ymir_data::repo::traits::sent::SentGrantFilter;
use ymir_data::ListSort;
use ymir_dataspace::ParticipantType;
use ymir_gnap::entities::{sent_grant, sent_interaction};
use ymir_gnap::finish::{ApprovedCallbackBody, CallbackBody};
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_gnap::grant_request::GrantKind;
use ymir_gnap::grant_response::{ErrorCode, GrantResponse, TokenAnswer};
use ymir_gnap::GrantStatus;
use ymir_oid4vc::entities::sent_verification;
use ymir_oid4vc::verification::VerificationStatus;
use ymir_wallet_client::types::{Oid4vcUri, PresentationChoice};
use ymir_wallet_client::HasWallet;

use super::{grant_relation, participant_plan, ParticipantRecordModule, SentPresentationModule};
use crate::errors::PeerErrors;
use crate::services::events::types::{GrantChange, VerificationAction};
use crate::services::{HasCallback, HasEvents, HasPeerConnector, HasRepo};
use crate::types::ReachProvider;
use crate::types::PENDING_GRANT_TTL_SECS;
use crate::types::{ResolvedPresentation, SentGrantView};

/// Onboarding with a peer through GNAP, presenting our credentials over OID4VP when asked.
#[async_trait]
pub trait PeerConnectorModule:
    HasPeerConnector
    + HasRepo
    + ParticipantRecordModule
    + HasCallback
    + HasWallet
    + HasEvents
    + SentPresentationModule
    + Send
    + Sync
    + 'static
{
    // ==========================================================================================
    // Sent grants: queries
    // ==========================================================================================

    /// Page of grants sent to peers, visible to the caller.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_all(
        &self,
        user: &UserInfo,
        filter: &SentGrantFilter,
        page: &Page,
        sort: &Sort,
    ) -> Outcome<Paginated<SentGrantView>> {
        let list_page = page.list_page(sort)?;
        let list_filter = filter.list_filter(user, GrantKind::AccessToken);
        let listed = self
            .repo()
            .sent_grant()
            .find_page(&list_filter, &list_page)
            .await?;
        let mut items = Vec::with_capacity(listed.items.len());
        for grant in listed.items {
            items.push(self.sent_grant_view(grant.seen_by(user)).await);
        }
        let sort_field = list_page.sort;
        Ok(Paginated::from_page(
            items,
            &page.clamped(),
            Some(listed.total),
            |last| {
                let last = &last.grant;
                let ts = match sort_field {
                    ListSort::Created => last.created_at,
                    ListSort::Updated => last.ended_at.unwrap_or(last.created_at),
                };
                Cursor::encode(&ts, &last.id)
            },
        ))
    }

    /// The access-token grant `id` as `user` may get it (see `sent_grant::Model::seen_by`), if it
    /// sees the grant; missing-resource error otherwise.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_by_id(&self, user: &UserInfo, id: &str) -> Outcome<sent_grant::Model> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_sees(&grant.user_id, &grant.role, &grant.visibility, id)?;
        Ok(grant.seen_by(user))
    }

    /// The grant with its resource request, as `user` may get it. Its interaction and
    /// verification, which carry the GNAP continuation token, only for who reaches the grant.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn get_by_id_with_details(&self, user: &UserInfo, id: &str) -> Outcome<Value> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_sees(&grant.user_id, &grant.role, &grant.visibility, id)?;
        let reaches = user.reaches(&grant.user_id, &grant.role);
        let resource_req = self.repo().resource_req().get_by_id(id).await?;
        let (interaction, verifications) = if reaches {
            (
                self.repo()
                    .sent_interaction()
                    .get_latest_by_grant(id)
                    .await
                    .ok(),
                self.repo().sent_verification().get_all_by_grant(id).await?,
            )
        } else {
            (None, Vec::new())
        };
        let grant = grant.seen_by(user);
        Ok(json!({
            "grant": grant,
            "resource_req": resource_req,
            "interaction": interaction,
            "verifications": verifications,
        }))
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn sweep_expired(&self, now: DateTime<Utc>) -> Outcome<u64> {
        let expired = self.repo().sent_grant().finalize_expired(now).await?;
        let stale = self
            .repo()
            .sent_grant()
            .finalize_stale_pending(now - Duration::seconds(PENDING_GRANT_TTL_SECS), now)
            .await?;
        self.repo()
            .sent_verification()
            .expire_stale_pending(now - Duration::seconds(PENDING_GRANT_TTL_SECS), now)
            .await?;
        Ok(expired + stale)
    }

    // ==========================================================================================
    // Flow entry points, called by the routers
    // ==========================================================================================

    /// Sends a grant request to the peer and follows its answer; the id of the new grant.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn req_peer_connection(
        &self,
        user: &UserInfo,
        payload: ReachProvider,
    ) -> Outcome<String> {
        let access = match payload.access.is_empty() {
            true => {
                let known = self.repo().participant().get_all(None, None).await?;
                let base = match listed_dsp_base(&known, &payload.id).await {
                    Some(base) => base,
                    None => self.peer_connector().discover_dsp_base(&payload.url).await,
                };
                AccessNeed::Catalog { base }.to_request()
            }
            false => payload.access.clone(),
        };
        let grant = self.peer_connector().build_grant_plan(user, payload);
        let interaction = self.peer_connector().build_interaction_plan(&grant.id);
        let resource_req = self
            .peer_connector()
            .build_resource_req_plan(&grant.id, access);

        let grant = self.repo().sent_grant().create(grant).await?;
        let interaction = self.repo().sent_interaction().create(interaction).await?;
        let resource_req = self.repo().resource_req().create(resource_req).await?;
        self.peer_event(&grant, GrantChange::Requested).await;

        let grant_resp = self
            .peer_connector()
            .send_grant_req(&grant, &interaction, &resource_req)
            .await?;

        let id = grant.id.clone();
        self.manage_what_resp(grant_resp, grant, interaction)
            .await?;
        Ok(id)
    }

    /// Handles the peer's callback: continues on approval, marks the grant rejected otherwise.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn manage_interaction_finish(&self, id: &str, payload: CallbackBody) -> Outcome<()> {
        match payload {
            CallbackBody::Approved(payload) => self.req_peer_continuation(id, payload).await,
            CallbackBody::Rejected(_payload) => self.manage_rejection(id).await,
        }
    }

    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn disconnect(&self, user: &UserInfo, id: &str) -> Outcome<()> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_reaches(&grant.user_id, &grant.role, id)?;
        if grant.status == GrantStatus::Approved && grant.managing_uri.is_some() {
            if let Err(e) = self.peer_connector().send_revocation_req(&grant).await {
                e.log();
            }
        }
        let grant = self.finalize_sent(grant).await?;
        self.peer_event(&grant, GrantChange::Disconnected).await;
        Ok(())
    }

    /// Answers the pending presentation request of grant `id` through the wallet, if `user`
    /// reaches the grant: acting needs more than seeing it (the verification shares its id).
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn process_oid4vp(
        &self,
        user: &UserInfo,
        id: &str,
        payload: Oid4vcUri,
    ) -> Outcome<sent_verification::Model> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_reaches(&grant.user_id, &grant.role, id)?;
        let verification = self.pending_at(&grant, &payload.uri).await?;
        self.manage_oid4vp(&grant, verification, &payload.uri).await
    }

    /// The pending presentation request of grant `id`, unanswered, with who asks for it checked.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn resolve_oid4vp(&self, user: &UserInfo, id: &str) -> Outcome<ResolvedPresentation> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_reaches(&grant.user_id, &grant.role, id)?;
        self.resolve_pending(&grant).await
    }

    /// Presents to the pending request of grant `id` the credentials of `choice` (the wallet's own
    /// without it), unless who asks for it is not the peer; the verification as it ended.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn present_oid4vp(
        &self,
        user: &UserInfo,
        id: &str,
        choice: Option<PresentationChoice>,
    ) -> Outcome<sent_verification::Model> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_reaches(&grant.user_id, &grant.role, id)?;
        let verification = self.present_pending(&grant, choice).await?;
        self.peer_presented_event(&grant, &verification).await;
        Ok(verification)
    }

    /// Refuses the pending presentation request of grant `id`.
    #[tracing::instrument(level = "info", skip_all, err, fields(user = %user.id()))]
    async fn refuse_oid4vp(&self, user: &UserInfo, id: &str) -> Outcome<()> {
        let grant = self.get_access_grant(id).await?;
        user.ensure_reaches(&grant.user_id, &grant.role, id)?;
        self.refuse_pending(&grant).await
    }

    // ==========================================================================================
    // Internal steps of the flow
    // ==========================================================================================

    /// The access-token grant `id`, whole; missing-resource error also for a VC request, which
    /// shares the table but is not served here. Visibility is up to the caller.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn get_access_grant(&self, id: &str) -> Outcome<sent_grant::Model> {
        let grant = self.repo().sent_grant().get_by_id(id).await?;
        if grant.kind != GrantKind::AccessToken {
            return Err(Errors::missing_resource(id, "grant not found"));
        }
        Ok(grant)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn finalize_sent(&self, mut grant: sent_grant::Model) -> Outcome<sent_grant::Model> {
        grant.status = GrantStatus::Finalized;
        grant.ended_at = Some(Utc::now());
        self.repo().sent_grant().update(grant).await
    }

    async fn peer_event(&self, grant: &sent_grant::Model, change: GrantChange) {
        self.events().sent_grant_change(grant, change).await;
    }

    async fn peer_presented_event(
        &self,
        grant: &sent_grant::Model,
        verification: &sent_verification::Model,
    ) {
        let action =
            if verification.status == ymir_oid4vc::verification::VerificationStatus::Verified {
                VerificationAction::Verified
            } else {
                VerificationAction::Failed
            };
        self.events()
            .sent_verification(grant, verification, action)
            .await;
    }

    /// Checks the callback, sends the GNAP continuation and follows its answer.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn req_peer_continuation(&self, id: &str, payload: ApprovedCallbackBody) -> Outcome<()> {
        let mut interaction = self
            .repo()
            .sent_interaction()
            .get_latest_by_grant(id)
            .await?;
        let grant = self.repo().sent_grant().get_by_id(id).await?;
        self.callback().apply_callback(&mut interaction, &payload);

        let result = self.callback().check_callback(&interaction, &grant);
        let interaction = self.repo().sent_interaction().update(interaction).await?;
        result?;

        let grant_resp = self.callback().send_continue_req(&interaction).await?;

        self.manage_what_resp(grant_resp, grant, interaction).await
    }

    /// Applies the peer's answer to the grant and its interaction and stores both, even when
    /// the answer is an error. Then, once the grant completes, stores the peer (if new; an
    /// existing one is left as it is) and the relation of the user who sent the grant with it;
    /// otherwise starts the presentation the peer asks for, or waits.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn manage_what_resp(
        &self,
        grant_resp: GrantResponse,
        mut grant: sent_grant::Model,
        mut interaction: sent_interaction::Model,
    ) -> Outcome<()> {
        let what_response =
            self.peer_connector()
                .manage_grant_resp(grant_resp, &mut grant, &mut interaction);
        let grant = self.repo().sent_grant().update(grant).await?;
        let _interaction = self.repo().sent_interaction().update(interaction).await?;
        if grant.status == GrantStatus::Finalized {
            self.peer_event(&grant, GrantChange::Rejected).await;
        }

        match what_response? {
            TokenAnswer::Granted(token) => {
                let mut resource_req = self.repo().resource_req().get_by_id(&grant.id).await?;
                let modified = resource_req.granted.is_some();
                resource_req.granted = Some(token.access.clone());
                self.repo().resource_req().update(resource_req).await?;
                if modified {
                    self.peer_event(&grant, GrantChange::Modified).await;
                    return Ok(());
                }
                let participant = participant_plan(&grant, ParticipantType::Agent);
                self.record_participant(participant, grant_relation(&grant))
                    .await?;
                self.peer_event(&grant, GrantChange::Approved).await;
                Ok(())
            }
            TokenAnswer::Presentation(uri) => self.manage_auto_oid4vp(&grant, &uri).await,
            TokenAnswer::Wait => Ok(()),
            TokenAnswer::Refused(error) => {
                let reason = format!("Provider said {}", error.code());
                Err(match error.code() {
                    ErrorCode::UserDenied | ErrorCode::RequestDenied => Errors::forbidden(reason),
                    _ => Errors::provider_grant(reason),
                })
            }
        }
    }

    /// Records the presentation request; presents right away when the grant is automatic.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn manage_auto_oid4vp(&self, grant: &sent_grant::Model, uri: &str) -> Outcome<()> {
        let verification = self
            .peer_connector()
            .build_verification_plan(uri, &grant.id)?;
        let verification = self.repo().sent_verification().create(verification).await?;

        if grant.auto {
            self.manage_oid4vp(grant, verification, uri)
                .await
                .map(|_| ())
        } else {
            Ok(())
        }
    }

    /// Verifies counterparty authenticity before presenting through the wallet.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn manage_oid4vp(
        &self,
        grant: &sent_grant::Model,
        mut verification: sent_verification::Model,
        uri: &str,
    ) -> Outcome<sent_verification::Model> {
        let checked = self.check_presentation(grant, uri).await?;
        if checked.verifier.blocks() {
            let reason = "The presentation request is not the counterpart's";
            verification.status = VerificationStatus::Failed;
            verification.reason = Some(reason.to_string());
            verification.ended_at = Some(Utc::now());
            let verification = self.repo().sent_verification().update(verification).await?;
            self.peer_presented_event(grant, &verification).await;
            return Err(Errors::security(reason));
        }
        match self.wallet().process_oid4vp(uri).await {
            Ok(_) => verification.status = VerificationStatus::Verified,
            Err(e) => {
                verification.status = VerificationStatus::Failed;
                verification.reason = Some(e.reason().to_string());
            }
        }
        verification.ended_at = Some(Utc::now());
        let verification = self.repo().sent_verification().update(verification).await?;
        self.peer_presented_event(grant, &verification).await;
        Ok(verification)
    }

    /// Finalizes grant `id`, as the peer rejected it.
    #[tracing::instrument(level = "info", skip_all, err)]
    async fn manage_rejection(&self, id: &str) -> Outcome<()> {
        let mut grant = self.repo().sent_grant().get_by_id(id).await?;
        if grant.status == GrantStatus::Approved {
            self.peer_event(&grant, GrantChange::ModificationRejected)
                .await;
            return Ok(());
        }
        grant.status = GrantStatus::Finalized;
        grant.ended_at = Some(Utc::now());
        let grant = self.repo().sent_grant().update(grant).await?;
        self.peer_event(&grant, GrantChange::Rejected).await;
        Ok(())
    }

    /// `grant` with what the peer granted; only an approved grant has anything to show.
    async fn sent_grant_view(&self, grant: sent_grant::Model) -> SentGrantView {
        let granted = match grant.status {
            GrantStatus::Approved => self
                .repo()
                .resource_req()
                .get_by_id(&grant.id)
                .await
                .ok()
                .and_then(|req| req.granted),
            _ => None,
        };
        SentGrantView { grant, granted }
    }
}
