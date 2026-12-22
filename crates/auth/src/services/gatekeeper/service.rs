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
use common_dsp::routes::auth::gate;
use tracing::info;
use ymir_client::http_client;
use ymir_client::ClientTrait;
use ymir_client::HttpBody;
use ymir_core::config::address::Transport;
use ymir_core::config::address::{AddressConfigTrait, ApiAddress};
use ymir_core::errors::{BadFormat, Errors, Outcome};
use ymir_core::types::access::RolePath;
use ymir_core::types::access::Visibility;
use ymir_core::types::Live;
use ymir_core::utils::{create_opaque_token, json_headers};
use ymir_crypto::capabilities::{HttpSig, SignedRequest};
use ymir_crypto::keys::KeyMaterial;
use ymir_gnap::continuation::{ContinueRequest, ModifyRequest};
use ymir_gnap::entities::resource_req;
use ymir_gnap::entities::{received_grant, received_interaction};
use ymir_gnap::finish::{
    ApprovedCallbackBody, CallbackBody, InteractionFinishResponse, InteractionSecrets,
    RejectedCallbackBody,
};
use ymir_gnap::grant_request::client::{Client, KeyProof};
use ymir_gnap::grant_request::interact::{
    FinishMethod, HashMethod, InteractRequest, InteractStart,
};
use ymir_gnap::grant_request::{GrantKind, GrantRequest, GrantRequestKind};
use ymir_http::extract::Extract;
use ymir_http::routes::base;
use ymir_vc::types::{VcRequirement, VcType};
use ymir_vc::Rejection;
use ymir_verifier::RequestedVcs;

use super::GateKeeperTrait;
use crate::services::constant_time_eq;

/// GNAP gatekeeper.
pub struct GnapGateKeeperService {
    address: ApiAddress,
    /// The credentials asked of every peer.
    requested_vcs: Live<RequestedVcs>,
}

impl GnapGateKeeperService {
    pub fn new(address: ApiAddress, requested_vcs: Live<RequestedVcs>) -> GnapGateKeeperService {
        GnapGateKeeperService {
            address,
            requested_vcs,
        }
    }

    fn interaction_plan(
        &self,
        grant_id: &str,
        key_source: KeyMaterial,
        interact: Option<InteractRequest>,
        continuation_id: Option<String>,
    ) -> Outcome<received_interaction::Plan> {
        let interact = interact.ok_or_else(|| {
            Errors::format(
                BadFormat::Received,
                "Petition malformed, interact field expected",
            )
        })?;

        if !interact.start.contains(&InteractStart::Oid4VP) {
            return Err(Errors::format(
                BadFormat::Received,
                "Expected interact method oid4vp",
            ));
        }

        let finish = interact.finish.ok_or_else(|| {
            Errors::format(
                BadFormat::Received,
                "Petition malformed. Expected inclusion of finish indicator in request",
            )
        })?;

        let method = match finish.method {
            FinishMethod::Other(other) => {
                return Err(Errors::not_impl(format!(
                    "Interact method {other} not supported"
                )))
            }
            supported => supported,
        };

        let callback_uri = finish.uri.ok_or_else(|| {
            Errors::format(
                BadFormat::Received,
                "Petition malformed. Expected inclusion of a callback uri in request",
            )
        })?;

        if let Some(HashMethod::Other(other)) = &finish.hash_method {
            return Err(Errors::not_impl(format!("Unsupported hash method {other}")));
        }
        // RFC 9635 §2.5.2: sha-256 unless the client says another.
        let hash_method = finish.hash_method.unwrap_or(HashMethod::Sha256);

        let host = format!("{}{}", self.address.base_url(Transport::Http), gate::PREFIX,);
        let grant_endpoint = format!("{host}{}", gate::ACCESS);
        let secrets = InteractionSecrets::new(&hash_method, &finish.nonce, &grant_endpoint)?;
        let continuation_endpoint = format!("{host}{}", base(gate::CONTINUE));
        let continuation_token = create_opaque_token();

        Ok(received_interaction::Plan {
            grant_id: grant_id.to_string(),
            start: interact.start,
            method,
            callback_uri,
            key_source,
            client_nonce: finish.nonce,
            hash_method,
            hints: interact.hints,
            secrets,
            continuation_endpoint,
            continuation_id,
            continuation_token,
            continuation_wait: None,
        })
    }
}

#[async_trait]
impl GateKeeperTrait for GnapGateKeeperService {
    fn required_vcs(&self, extras: &[VcType]) -> Vec<VcRequirement> {
        let mut vcs = self.requested_vcs.get().vcs_requested.clone();
        for extra in extras {
            let extra = VcRequirement::from(extra.clone());
            if !vcs.contains(&extra) {
                vcs.push(extra);
            }
        }
        vcs
    }

    fn build_grant_plan(
        &self,
        role: Option<RolePath>,
        visibility: Option<Visibility>,
        client: &Client,
    ) -> Outcome<received_grant::Plan> {
        let nick = client.name().ok_or_else(|| {
            Errors::format(
                BadFormat::Received,
                "Missing field client.display.name (used for nick) in the petition",
            )
        })?;

        let id = uuid::Uuid::new_v4().to_string();

        Ok(received_grant::Plan {
            id: id.clone(),
            role: role.unwrap_or_else(RolePath::root),
            visibility: visibility.unwrap_or(Visibility::Private),
            participant_nick: nick.to_string(),
            extra_fields: Some(client.extra_fields()),
            vc_type_config: None,
            kind: GrantKind::AccessToken,
        })
    }
    fn build_resource_req_plan(
        &self,
        id: &str,
        grant_request_kind: GrantRequestKind,
    ) -> Outcome<resource_req::Model> {
        let access_req = match grant_request_kind {
            GrantRequestKind::AccessToken { access_token } => access_token,
            GrantRequestKind::CredentialRequest { .. } => {
                return Err(Errors::format(
                    BadFormat::Received,
                    "Unable to issue credentials, just tokens",
                ))
            }
        };
        if access_req.access.is_empty() {
            return Err(Errors::format(BadFormat::Received, "Empty access"));
        }

        Ok(resource_req::Model {
            id: id.to_string(),
            access: access_req.access,
            granted: None,
            label: access_req.label,
            flags: access_req.flags,
        })
    }

    fn build_interaction_plan(
        &self,
        id: &str,
        client: Client,
        interact: Option<InteractRequest>,
    ) -> Outcome<received_interaction::Plan> {
        info!("Managing Grant Request");
        self.interaction_plan(id, client.key.material, interact, None)
    }

    fn build_round_plan(
        &self,
        previous: &received_interaction::Model,
        interact: Option<InteractRequest>,
    ) -> Outcome<received_interaction::Plan> {
        self.interaction_plan(
            &previous.grant_id,
            previous.key_source.clone(),
            interact,
            Some(previous.continuation_id.clone()),
        )
    }

    fn validate_grant_req(&self, payload: &Bytes, headers: &HeaderMap) -> Outcome<GrantRequest> {
        info!("Validating grant request");
        let grant_request: GrantRequest = serde_json::from_slice(payload)?;

        match grant_request.client.key.proof {
            KeyProof::HttpSig => {}
            other => {
                return Err(Errors::not_impl(format!(
                    "Proof method {other} not implemented"
                )))
            }
        }

        let grant_endpoint = format!(
            "{}{}{}",
            self.address.base_url(Transport::Http),
            gate::PREFIX,
            gate::ACCESS,
        );
        let signed = SignedRequest {
            method: "POST",
            url: &grant_endpoint,
            body: payload,
        };
        HttpSig::verify(headers, &grant_request.client.key.material, &signed)?;

        Ok(grant_request)
    }

    fn validate_cont_req(
        &self,
        interaction: &received_interaction::Model,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<()> {
        info!("Validating continuing request");

        let continue_req: ContinueRequest = serde_json::from_slice(payload)?;

        let signed = SignedRequest {
            method: "POST",
            url: &interaction.continuation_endpoint,
            body: payload,
        };
        HttpSig::verify(headers, &interaction.key_source, &signed)?;

        if !constant_time_eq(
            continue_req.interact_ref.as_bytes(),
            interaction.interact_ref.as_bytes(),
        ) {
            return Err(Errors::security("Interact reference mismatch"));
        }

        let token = Extract::gnap_token(headers)?;
        if !constant_time_eq(token.as_bytes(), interaction.continuation_token.as_bytes()) {
            return Err(Errors::security("Continuation token mismatch"));
        }
        Ok(())
    }

    fn validate_modify_req(
        &self,
        interaction: &received_interaction::Model,
        payload: &Bytes,
        headers: &HeaderMap,
    ) -> Outcome<ModifyRequest> {
        info!("Validating grant modification");
        let signed = SignedRequest {
            method: "PATCH",
            url: &interaction.continuation_endpoint,
            body: payload,
        };
        HttpSig::verify(headers, &interaction.key_source, &signed)?;

        let token = Extract::gnap_token(headers)?;
        if !constant_time_eq(token.as_bytes(), interaction.continuation_token.as_bytes()) {
            return Err(Errors::security("Continuation token mismatch"));
        }

        let modify: ModifyRequest = serde_json::from_slice(payload)?;
        if modify.access_token.access.is_empty() {
            return Err(Errors::format(BadFormat::Received, "Empty access"));
        }
        Ok(modify)
    }

    #[tracing::instrument(level = "info", skip_all, err)]
    async fn finish_interaction(
        &self,
        interaction: &received_interaction::Model,
        verification_result: Outcome<()>,
    ) -> Outcome<InteractionFinishResponse> {
        info!("Finishing interaction");
        let reason = verification_result
            .as_ref()
            .err()
            .and_then(Rejection::public_reason)
            .map(str::to_string);
        match interaction.method {
            FinishMethod::Redirect => match verification_result {
                Ok(_) => {
                    let uri = format!(
                        "{}?hash={}&interact_ref={}",
                        interaction.callback_uri, interaction.hash, interaction.interact_ref
                    );
                    Ok(InteractionFinishResponse::Success(Some(uri)))
                }
                Err(e) => {
                    e.log();
                    let public = reason.as_deref().unwrap_or("verification rejected");
                    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
                    serializer.append_pair("rejected", public);
                    let sep = if interaction.callback_uri.contains('?') {
                        '&'
                    } else {
                        '?'
                    };
                    let uri = format!("{}{}{}", interaction.callback_uri, sep, serializer.finish());
                    Ok(InteractionFinishResponse::Failure {
                        redirect: Some(uri),
                        reason,
                    })
                }
            },
            FinishMethod::Push => {
                let (body, was_approved) = match verification_result {
                    Ok(_) => (
                        CallbackBody::Approved(ApprovedCallbackBody {
                            interact_ref: interaction.interact_ref.clone(),
                            hash: interaction.hash.clone(),
                        }),
                        true,
                    ),
                    Err(e) => {
                        e.log();
                        let public = reason
                            .clone()
                            .unwrap_or_else(|| "verification rejected".to_string());
                        (
                            CallbackBody::Rejected(RejectedCallbackBody { rejected: public }),
                            false,
                        )
                    }
                };

                http_client()
                    .post(
                        &interaction.callback_uri,
                        Some(json_headers()),
                        HttpBody::json(&body)?,
                    )
                    .await?;

                if was_approved {
                    Ok(InteractionFinishResponse::Success(None))
                } else {
                    Ok(InteractionFinishResponse::Failure {
                        redirect: None,
                        reason,
                    })
                }
            }
            FinishMethod::Other(_) => {
                unreachable!("build_interaction_plan filters out this state")
            }
        }
    }
}
