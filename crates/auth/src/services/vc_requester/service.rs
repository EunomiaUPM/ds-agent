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

use std::sync::Arc;

use crate::errors::PeerErrors;
use crate::services::GnapSigner;
use async_trait::async_trait;
use common::routes::auth::vc_request;
use tracing::info;
use ymir_client::ClientTrait;
use ymir_client::HttpBody;
use ymir_client::{http_client, ResponseExt};
use ymir_core::config::address::Transport;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress};
use ymir_core::entities::{participant, participant_relation};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_core::types::access::Visibility;
use ymir_core::types::Live;
use ymir_core::types::ParticipantType;
use ymir_core::utils::{base_url, require_field};
use ymir_crypto::capabilities::SignedRequest;
use ymir_gnap::entities::{sent_grant, sent_interaction};
use ymir_gnap::grant_request::interact::{FinishMethod, InteractStart};
use ymir_gnap::grant_request::{GrantKind, GrantRequest};
use ymir_gnap::grant_response::{CredentialAnswer, GrantResponse};
use ymir_gnap::GrantStatus;
use ymir_http::routes::fill;
use ymir_oid4vc::entities::sent_verification;
use ymir_vault::VaultTrait;

use super::VcRequesterTrait;
use crate::config::EntityClientConfig;
use crate::types::ReachAuthority;

pub struct VcRequesterService {
    signer: GnapSigner,
    address: ApiAddress,
    client: Live<EntityClientConfig>,
}

impl VcRequesterService {
    pub fn new(
        vault: Arc<dyn VaultTrait>,
        address: ApiAddress,
        client: Live<EntityClientConfig>,
    ) -> Self {
        VcRequesterService {
            signer: GnapSigner::new(vault),
            address,
            client,
        }
    }
}

#[async_trait]
impl VcRequesterTrait for VcRequesterService {
    fn build_grant_plan(&self, user_info: &UserInfo, payload: ReachAuthority) -> sent_grant::Plan {
        sent_grant::Plan {
            id: uuid::Uuid::new_v4().to_string(),
            role: user_info.role().clone(),
            user_id: user_info.id().to_string(),
            username: user_info.username().map(ToString::to_string),
            participant_id: payload.id,
            participant_nick: payload.nick,
            visibility: Visibility::Public,
            grant_endpoint: payload.url,
            vc_type_config: Some(vec![payload.vc_type]),
            auto: Some(payload.auto),
            requested: true,
            kind: GrantKind::CredentialRequest,
        }
    }
    fn build_interaction_plan(&self, id: &str, start: InteractStart) -> sent_interaction::Plan {
        let callback_uri = format!(
            "{}{}{}",
            self.address.base_url(Transport::Http),
            vc_request::PREFIX,
            fill(vc_request::CALLBACK, id)
        );

        let start = match start {
            InteractStart::Other(_) => InteractStart::Other(String::new()),
            other => other,
        };

        sent_interaction::Plan {
            grant_id: id.to_string(),
            start: vec![start],
            method: FinishMethod::Push,
            callback_uri,
            hash_method: None,
            hints: None,
        }
    }

    fn build_verification_plan(&self, uri: &str, id: &str) -> Outcome<sent_verification::Plan> {
        info!("Saving verification data");
        sent_verification::Plan::from_uri(id, uri)
    }

    fn build_authority_plan(&self, grant: &sent_grant::Model) -> participant::Plan {
        let base_url = base_url(&grant.grant_endpoint);
        participant::Plan {
            participant_id: grant.participant_id.clone(),
            participant_nick: grant.participant_nick.clone(),
            participant_type: ParticipantType::Authority,
            base_url,
            extra_fields: None,
        }
    }

    fn build_auth_relation(&self, grant: &sent_grant::Model) -> participant_relation::Model {
        participant_relation::Model {
            user_id: grant.user_id.clone(),
            username: grant.username.clone(),
            participant_id: grant.participant_id.clone(),
            role: grant.role.clone(),
            visibility: grant.visibility.clone(),
        }
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn send_grant_req(
        &self,
        grant: &sent_grant::Model,
        interaction: &sent_interaction::Model,
    ) -> Outcome<GrantResponse> {
        info!("Sending grant request request to authority");

        let vc_type_config = require_field(grant.vc_type_config.as_ref(), "vc_type_config")?;
        let cert = self.signer.cert().await?;
        let client = self.client.get().gnap_client(&cert);

        let grant_request = GrantRequest::new_vc(
            client,
            vc_type_config.clone(),
            interaction.interact_request(),
        );

        let body = HttpBody::json_bytes(&grant_request)?;
        let signed = SignedRequest {
            method: "POST",
            url: &grant.grant_endpoint,
            body: body.as_bytes().unwrap_or_default(),
        };
        let headers = self.signer.headers(&signed, None).await?;

        let res = http_client()
            .post(&grant.grant_endpoint, Some(headers), body)
            .await?;

        res.parse_json().await
    }

    fn manage_grant_resp(
        &self,
        response: GrantResponse,
        grant: &mut sent_grant::Model,
        interaction: &mut sent_interaction::Model,
    ) -> Outcome<CredentialAnswer> {
        if let GrantResponse::Pending(pending) = &response {
            grant.as_assigned_id = pending.instance_id.clone();
            interaction.apply_pending(pending);
        }
        let answer = response
            .credential_answer()
            .map_err(|e| Errors::authority_grant(e.reason().to_string()))?;
        match &answer {
            CredentialAnswer::Offer(uri) => {
                grant.status = GrantStatus::Approved;
                grant.vc_uri = Some(uri.clone());
                grant.ended_at = Some(chrono::Utc::now());
            }
            CredentialAnswer::Presentation(_) => grant.status = GrantStatus::Pending,
            CredentialAnswer::Wait => grant.status = GrantStatus::Processing,
            CredentialAnswer::Refused(_) => {
                grant.status = GrantStatus::Finalized;
                grant.ended_at = Some(chrono::Utc::now());
            }
        }
        Ok(answer)
    }
}
