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

use super::PeerConnectorTrait;
use crate::config::EntityClientConfig;
use crate::errors::PeerErrors;
use crate::services::GnapSigner;
use crate::types::ReachProvider;
use async_trait::async_trait;
use axum::http::{HeaderMap, Method};
use common::dsp_common::paths;
use common::dsp_common::well_known_types::VersionResponse;
use common::routes::auth::{gate, peer_connection};
use serde_json::Value;
use tracing::info;
use ymir_client::HttpBody;
use ymir_client::{http_client, ResponseExt};
use ymir_client::{ClientExt, ClientTrait};
use ymir_core::config::address::Transport;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress};
use ymir_core::entities::{participant, participant_relation};
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::UserInfo;
use ymir_core::types::Live;
use ymir_core::types::ParticipantType;
use ymir_core::utils::{base_url, require_field};
use ymir_crypto::capabilities::SignedRequest;
use ymir_gnap::continuation::ModifyRequest;
use ymir_gnap::entities::resource_req;
use ymir_gnap::entities::{sent_grant, sent_interaction};
use ymir_gnap::grant_request::access::{AccessTokenRequest, ResourceAccess};
use ymir_gnap::grant_request::interact::{FinishMethod, InteractStart};
use ymir_gnap::grant_request::{GrantKind, GrantRequest};
use ymir_gnap::grant_response::{ApprovedResponse, GrantResponse, RotationAnswer, TokenAnswer};
use ymir_gnap::GrantStatus;
use ymir_http::routes::fill;
use ymir_oid4vc::entities::sent_verification;
use ymir_vault::VaultTrait;
use ymir_wallet_client::http::WalletRoutes;

const DSPACE_VERSION: &str = "/.well-known/dspace-version";

/// GNAP client towards peers; reads the agent's certificate from the vault.
pub struct GnapPeerConnectorService {
    signer: GnapSigner,
    address: ApiAddress,
    client: Live<EntityClientConfig>,
}

impl GnapPeerConnectorService {
    pub fn new(
        vault: Arc<dyn VaultTrait>,
        address: ApiAddress,
        client: Live<EntityClientConfig>,
    ) -> GnapPeerConnectorService {
        GnapPeerConnectorService {
            signer: GnapSigner::new(vault),
            address,
            client,
        }
    }

    async fn managing_headers(
        &self,
        grant: &sent_grant::Model,
        method: &str,
    ) -> Outcome<HeaderMap> {
        let uri = require_field(grant.managing_uri.as_ref(), "managing uri")?;
        let token = require_field(grant.managing_token.as_ref(), "managing token")?;
        let signed = SignedRequest {
            method,
            url: uri,
            body: &[],
        };
        self.signer.headers(&signed, Some(token)).await
    }
}

#[async_trait]
impl PeerConnectorTrait for GnapPeerConnectorService {
    fn build_grant_plan(&self, user_info: &UserInfo, payload: ReachProvider) -> sent_grant::Plan {
        sent_grant::Plan {
            id: uuid::Uuid::new_v4().to_string(),
            user_id: user_info.id().to_string(),
            username: user_info.username().map(ToString::to_string),
            role: user_info.role().clone(),
            participant_id: payload.id,
            participant_nick: payload.nick,
            visibility: payload.visibility,
            vc_type_config: None,
            grant_endpoint: payload.url,
            auto: Some(payload.auto),
            requested: payload.requested,
            kind: GrantKind::AccessToken,
        }
    }
    fn build_interaction_plan(&self, id: &str) -> sent_interaction::Plan {
        let callback_uri = format!(
            "{}{}{}",
            self.address.base_url(Transport::Http),
            peer_connection::PREFIX,
            fill(peer_connection::CALLBACK, id)
        );

        sent_interaction::Plan {
            grant_id: id.to_string(),
            start: vec![InteractStart::Oid4VP],
            method: FinishMethod::Push,
            callback_uri,
            hash_method: None,
            hints: None,
        }
    }
    fn build_resource_req_plan(
        &self,
        id: &str,
        access: Vec<ResourceAccess>,
    ) -> resource_req::Model {
        resource_req::Model {
            id: id.to_string(),
            access,
            granted: None,
            label: None,
            flags: None,
        }
    }

    fn build_verification_plan(&self, uri: &str, id: &str) -> Outcome<sent_verification::Plan> {
        info!("Saving verification data");
        sent_verification::Plan::from_uri(id, uri)
    }

    fn build_mate_plan(&self, grant: &sent_grant::Model) -> participant::Plan {
        let base_url = base_url(&grant.grant_endpoint);
        participant::Plan {
            participant_id: grant.participant_id.clone(),
            participant_nick: grant.participant_nick.clone(),
            participant_type: ParticipantType::Agent,
            base_url,
            extra_fields: None,
        }
    }

    fn build_mate_relation(&self, grant: &sent_grant::Model) -> participant_relation::Model {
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
        resource_req: &resource_req::Model,
    ) -> Outcome<GrantResponse> {
        info!("Sending request to establish connection with peer");

        let cert = self.signer.cert().await?;
        let client = self.client.get().gnap_client(&cert);

        let grant_request = GrantRequest::new_token(
            client,
            resource_req.access.clone(),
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

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn send_modify_req(
        &self,
        previous: &sent_interaction::Model,
        round: &sent_interaction::Model,
        resource_req: &resource_req::Model,
    ) -> Outcome<GrantResponse> {
        info!("Asking a peer to modify a grant");
        let uri = require_field(previous.continuation_endpoint.as_ref(), "continuation uri")?;
        let token = require_field(previous.continuation_token.as_ref(), "continuation token")?;
        let modify = ModifyRequest {
            access_token: AccessTokenRequest {
                access: resource_req.access.clone(),
                label: resource_req.label.clone(),
                flags: resource_req.flags.clone(),
            },
            interact: Some(round.interact_request()),
        };
        let body = HttpBody::json_bytes(&modify)?;
        let signed = SignedRequest {
            method: "PATCH",
            url: uri,
            body: body.as_bytes().unwrap_or_default(),
        };
        let headers = self.signer.headers(&signed, Some(token)).await?;

        let res = http_client()
            .request(Method::PATCH, uri, Some(headers), body)
            .await?;
        res.parse_json().await
    }

    async fn discover_dsp_base(&self, grant_endpoint: &str) -> String {
        let origin = base_url(grant_endpoint);
        let origin = origin.trim_end_matches('/');
        let path = http_client()
            .get_json::<VersionResponse>(&format!("{origin}{DSPACE_VERSION}"), None)
            .await
            .ok()
            .and_then(|versions| versions.protocol_versions.into_iter().next())
            .map(|version| version.path);
        match path {
            Some(path) if path.starts_with("http") => path.trim_end_matches('/').to_string(),
            Some(path) => format!("{origin}{}", path.trim_end_matches('/')),
            None => format!("{origin}{}", paths::DSP_CURRENT),
        }
    }

    fn manage_grant_resp(
        &self,
        response: GrantResponse,
        grant: &mut sent_grant::Model,
        interaction: &mut sent_interaction::Model,
    ) -> Outcome<TokenAnswer> {
        let modifying = grant.status == GrantStatus::Approved;
        if let GrantResponse::Pending(pending) = &response {
            grant.as_assigned_id = pending.instance_id.clone();
            interaction.apply_pending(pending);
        }
        let answer = response
            .token_answer()
            .map_err(|e| Errors::provider_grant(e.reason().to_string()))?;
        match &answer {
            TokenAnswer::Granted(token) => {
                grant.status = GrantStatus::Approved;
                if let GrantResponse::Approved(ApprovedResponse {
                    r#continue: Some(continuation),
                    ..
                }) = &response
                {
                    interaction.apply_continuation(continuation);
                }
                grant.apply_token(token.as_ref().clone());
            }
            TokenAnswer::Presentation(_) if !modifying => grant.status = GrantStatus::Pending,
            TokenAnswer::Wait => grant.status = GrantStatus::Processing,
            TokenAnswer::Refused(_) if !modifying => {
                grant.status = GrantStatus::Finalized;
                grant.ended_at = Some(chrono::Utc::now());
            }
            TokenAnswer::Presentation(_) | TokenAnswer::Refused(_) => {}
        }
        Ok(answer)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn send_rotation_req(&self, grant: &sent_grant::Model) -> Outcome<GrantResponse> {
        info!("Rotating the token of a grant with a peer");
        let uri = require_field(grant.managing_uri.as_ref(), "managing uri")?;
        let headers = self.managing_headers(grant, "POST").await?;
        let res = http_client()
            .post(uri, Some(headers), HttpBody::None)
            .await?;
        res.parse_json().await
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn send_revocation_req(&self, grant: &sent_grant::Model) -> Outcome<()> {
        info!("Revoking the token of a grant with a peer");
        let uri = require_field(grant.managing_uri.as_ref(), "managing uri")?;
        let headers = self.managing_headers(grant, "DELETE").await?;
        http_client()
            .delete(uri, Some(headers), HttpBody::None)
            .await?
            .ensure_success()
            .await?;
        Ok(())
    }

    fn apply_rotation_resp(
        &self,
        response: GrantResponse,
        grant: &mut sent_grant::Model,
    ) -> Outcome<RotationAnswer> {
        let answer = response
            .rotation_answer()
            .map_err(|e| Errors::provider_grant(e.reason().to_string()))?;
        if let RotationAnswer::Rotated(token) = &answer {
            grant.apply_token(token.as_ref().clone());
        }
        Ok(answer)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn discover_gate(&self, base_url: &str) -> Outcome<String> {
        let base_url = base_url.trim_end_matches('/');
        let did_doc: Value = http_client()
            .get_json(&format!("{base_url}{}", WalletRoutes::DID_DOC), None)
            .await?;
        let advertised = did_doc
            .get("service")
            .and_then(Value::as_array)
            .and_then(|services| {
                services.iter().find(|service| {
                    service.get("type").and_then(Value::as_str) == Some("AuthorizationServer")
                })
            })
            .and_then(|service| service.get("serviceEndpoint"))
            .and_then(Value::as_str)
            .map(|endpoint| endpoint.trim_end_matches('/').to_string());
        let gate_url = match advertised {
            Some(gate_url) => gate_url,
            None => format!("{base_url}{}{}", self.address.api_path(), gate::PREFIX),
        };
        Ok(format!("{gate_url}{}", gate::ACCESS))
    }
}
