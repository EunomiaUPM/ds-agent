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

//! Records of the auth flows as the repositories would return them.
//!
//! Sent grants belong to a user (`user_id` + `role`); received grants only have the role that
//! handles them. Resource requests hang 1:1 from their grant by id; interactions and
//! verifications by `grant_id` (here, the same id).

use chrono::Utc;
use serde_json::json;
use ymir_core::entities::{participant, participant_relation};
use ymir_gnap::access_token::{BoundToken, TokenManagement};
use ymir_gnap::entities::received_grant;
use ymir_gnap::entities::received_interaction;
use ymir_gnap::entities::resource_req;
use ymir_gnap::entities::sent_grant;
use ymir_gnap::entities::sent_interaction;
use ymir_gnap::finish::InteractionSecrets;
use ymir_gnap::grant_request::access::ResourceAccess;
use ymir_gnap::grant_request::client::{Client, ClientKey, KeyProof};
use ymir_gnap::grant_request::interact::{FinishMethod, HashMethod, InteractStart};
use ymir_gnap::grant_request::{GrantKind, GrantRequest};
use ymir_gnap::grant_response::GrantResponse;
use ymir_gnap::GrantStatus;
use ymir_oid4vc::entities::received_verification;
use ymir_oid4vc::entities::sent_verification;
use ymir_vc::entities::vc;
use ymir_vc::vcs::EncodedVc;
// use ymir_vc::VCJwtClaims;
use ymir_core::types::access::RolePath;
use ymir_core::types::access::Visibility;
use ymir_core::types::ParticipantType;
use ymir_core::utils::encode_url_safe_no_pad;
use ymir_crypto::jwt::{Jwt, JwtClaims};
use ymir_crypto::keys::KeyMaterial;
use ymir_oid4vc::verification::{PresentedVcs, VerificationStatus};
use ymir_vc::types::{VcFormat, VcTypeConfig};
use ymir_vc::vcs::VcPayload;

use auth::types::{ReachAuthority, ReachProvider};
use ymir_gaiax::vc_types;

/// Role path from a literal of the tests.
pub fn role(path: &str) -> RolePath {
    path.parse().expect("valid role path")
}

// ==========================================================================================
// Sent grants (ours): access tokens and VC requests, owned by a user
// ==========================================================================================

/// Access-token grant `user_id` (under `role_path`) sent to the peer; `auto` presents without
/// manual steps.
pub fn sent_grant(user_id: &str, role_path: &str, id: &str, auto: bool) -> sent_grant::Model {
    sent_grant::Model {
        id: id.to_string(),
        role: role(role_path),
        user_id: user_id.to_string(),
        username: None,
        participant_id: "did:web:peer".to_string(),
        participant_nick: "peer".to_string(),
        visibility: Visibility::Private,
        grant_endpoint: "http://peer/gnap/grant".to_string(),
        kind: GrantKind::AccessToken,
        status: GrantStatus::Pending,
        final_token: None,
        final_expires_at: None,
        managing_uri: None,
        managing_token: None,
        managing_expires_at: None,
        vc_type_config: None,
        vc_uri: None,
        as_assigned_id: None,
        auto,
        requested: true,
        created_at: Utc::now(),
        ended_at: None,
    }
}

/// VC request `user_id` (under `role_path`) sent to the authority; `auto` redeems the offer
/// without manual steps.
pub fn vc_request(user_id: &str, role_path: &str, id: &str, auto: bool) -> sent_grant::Model {
    sent_grant::Model {
        participant_id: "did:web:authority".to_string(),
        participant_nick: "authority".to_string(),
        visibility: Visibility::Public,
        kind: GrantKind::CredentialRequest,
        ..sent_grant(user_id, role_path, id, auto)
    }
}

pub fn sent_grant_plan(user_id: &str, role_path: &str, id: &str) -> sent_grant::Plan {
    sent_grant::Plan {
        id: id.to_string(),
        role: role(role_path),
        user_id: user_id.to_string(),
        username: None,
        participant_id: "did:web:peer".to_string(),
        participant_nick: "peer".to_string(),
        visibility: Visibility::Private,
        vc_type_config: None,
        grant_endpoint: "http://peer/gnap/grant".to_string(),
        kind: GrantKind::AccessToken,
        auto: Some(true),
        requested: true,
    }
}

pub fn sent_interaction(id: &str) -> sent_interaction::Model {
    sent_interaction::Model {
        id: id.to_string(),
        grant_id: id.to_string(),
        start: vec![InteractStart::Oid4VP],
        method: FinishMethod::Push,
        callback_uri: "http://me/callback".to_string(),
        client_nonce: "client-nonce".to_string(),
        hash_method: HashMethod::Sha256,
        hints: None,
        continuation_endpoint: None,
        continuation_token: None,
        continuation_wait: None,
        as_nonce: None,
        oidc_vp_uri: None,
        interact_ref: None,
        hash: None,
        created_at: Utc::now(),
    }
}

pub fn sent_interaction_plan(id: &str) -> sent_interaction::Plan {
    sent_interaction::Plan {
        grant_id: id.to_string(),
        start: vec![InteractStart::Oid4VP],
        method: FinishMethod::Push,
        callback_uri: "http://me/callback".to_string(),
        hash_method: None,
        hints: None,
    }
}

pub fn sent_verification(id: &str) -> sent_verification::Model {
    sent_verification::Model {
        id: id.to_string(),
        grant_id: id.to_string(),
        uri: "openid4vp://peer".to_string(),
        scheme: "openid4vp".to_string(),
        response_type: "vp_token".to_string(),
        client_id: "peer".to_string(),
        response_mode: "direct_post".to_string(),
        request_uri: "http://peer/request".to_string(),
        client_id_prefix: "redirect_uri".to_string(),
        nonce: "nonce".to_string(),
        response_uri: "http://peer/verify".to_string(),
        status: VerificationStatus::Pending,
        created_at: Utc::now(),
        ended_at: None,
        reason: None,
    }
}

pub fn sent_verification_plan(id: &str) -> sent_verification::Plan {
    sent_verification::Plan {
        grant_id: id.to_string(),
        uri: "openid4vp://peer".to_string(),
        scheme: "openid4vp".to_string(),
        response_type: "vp_token".to_string(),
        client_id: "peer".to_string(),
        response_mode: "direct_post".to_string(),
        request_uri: "http://peer/request".to_string(),
        client_id_prefix: "redirect_uri".to_string(),
        nonce: "nonce".to_string(),
        response_uri: "http://peer/verify".to_string(),
    }
}

pub fn issued_token_response(token: &str, req: &resource_req::Model) -> GrantResponse {
    let managing = TokenManagement::new("http://peer/gate/token/m-1", BoundToken::new("managing"));
    GrantResponse::token_issued(req.access_token(token), 3600, managing, None)
}

pub fn resource_req(id: &str) -> resource_req::Model {
    resource_req::Model {
        id: id.to_string(),
        access: vec![ResourceAccess::datasets_of(
            "http://peer/dsp/current/catalog/datasets",
        )],
        granted: None,
        label: None,
        flags: None,
    }
}

// ==========================================================================================
// Received grants (a peer's): handled by a role
// ==========================================================================================

/// Grant a peer sent us, handled by `role_path`, public and not approved yet.
pub fn recv_grant(role_path: &str, id: &str) -> received_grant::Model {
    received_grant::Model {
        id: id.to_string(),
        role: role(role_path),
        visibility: Visibility::Public,
        participant_nick: "peer".to_string(),
        participant_id: None,
        kind: GrantKind::AccessToken,
        final_token_hash: None,
        final_expires_at: None,
        managing_id: None,
        managing_token_hash: None,
        managing_expires_at: None,
        vc_type_config: None,
        status: GrantStatus::Pending,
        created_at: Utc::now(),
        ended_at: None,
    }
}

pub fn recv_grant_plan(role_path: &str, id: &str) -> received_grant::Plan {
    received_grant::Plan {
        id: id.to_string(),
        role: role(role_path),
        visibility: Visibility::Public,
        participant_nick: "peer".to_string(),
        vc_type_config: None,
        kind: GrantKind::AccessToken,
    }
}

pub fn recv_interaction(id: &str) -> received_interaction::Model {
    received_interaction::Model {
        id: id.to_string(),
        grant_id: id.to_string(),
        start: vec![InteractStart::Oid4VP],
        method: FinishMethod::Push,
        callback_uri: "http://peer/callback".to_string(),
        key_source: KeyMaterial::PublicKey(json!({})),
        client_nonce: "client-nonce".to_string(),
        hash_method: HashMethod::Sha256,
        hints: None,
        continuation_endpoint: "http://me/gnap/continue/cont-1".to_string(),
        continuation_id: "cont-1".to_string(),
        continuation_token: "cont-token".to_string(),
        continuation_wait: None,
        as_nonce: "as-nonce".to_string(),
        interact_ref: "interact-ref".to_string(),
        hash: "hash".to_string(),
        created_at: Utc::now(),
    }
}

pub fn recv_interaction_plan(id: &str) -> received_interaction::Plan {
    received_interaction::Plan {
        grant_id: id.to_string(),
        start: vec![InteractStart::Oid4VP],
        method: FinishMethod::Push,
        callback_uri: "http://peer/callback".to_string(),
        key_source: KeyMaterial::PublicKey(json!({})),
        client_nonce: "client-nonce".to_string(),
        hash_method: HashMethod::Sha256,
        hints: None,
        secrets: InteractionSecrets {
            as_nonce: "as-nonce".to_string(),
            interact_ref: "interact-ref".to_string(),
            hash: "hash".to_string(),
        },
        continuation_endpoint: "http://me/gnap/continue/cont-1".to_string(),
        continuation_id: None,
        continuation_token: "cont-token".to_string(),
        continuation_wait: None,
    }
}

/// Verification of a presentation; `holder` is set once the peer presented.
pub fn recv_verification(id: &str, holder: Option<&str>) -> received_verification::Model {
    received_verification::Model {
        id: id.to_string(),
        grant_id: id.to_string(),
        state: "state-1".to_string(),
        nonce: "nonce".to_string(),
        vc_type: vec![vc_types::LEGAL_PERSON.into()],
        audience: "http://me/verify".to_string(),
        holder: holder.map(str::to_string),
        vpt: None,
        vcs: PresentedVcs::default(),
        status: VerificationStatus::Pending,
        created_at: Utc::now(),
        ended_at: None,
    }
}

pub fn recv_verification_plan(id: &str) -> received_verification::Plan {
    received_verification::Plan {
        grant_id: id.to_string(),
        audience: "http://me/verify".to_string(),
        vc_type: vec![vc_types::LEGAL_PERSON.into()],
    }
}

// ==========================================================================================
// Participants and who added them
// ==========================================================================================

/// A participant, global to the connector.
pub fn participant(id: &str) -> participant::Model {
    participant::Model {
        participant_id: id.to_string(),
        participant_nick: "peer".to_string(),
        participant_type: ParticipantType::Agent,
        base_url: "http://peer".to_string(),
        saved_at: Utc::now(),
        last_interaction: Utc::now(),
        extra_fields: json!({"color": "blue"}),
    }
}

pub fn participant_plan(id: &str) -> participant::Plan {
    participant::Plan {
        participant_id: id.to_string(),
        participant_nick: "peer".to_string(),
        participant_type: ParticipantType::Agent,
        base_url: "http://peer".to_string(),
        extra_fields: None,
    }
}

/// Relation of `user_id` (under `role_path`) with participant `id`, private.
pub fn relation(user_id: &str, role_path: &str, id: &str) -> participant_relation::Model {
    participant_relation::Model {
        user_id: user_id.to_string(),
        participant_id: id.to_string(),
        username: None,
        role: role(role_path),
        visibility: Visibility::Private,
    }
}

// ==========================================================================================
// Payloads
// ==========================================================================================

pub fn reach_provider() -> ReachProvider {
    ReachProvider {
        id: "did:web:peer".to_string(),
        nick: "peer".to_string(),
        url: "http://peer".to_string(),
        access: vec![ResourceAccess::datasets_of(
            "http://peer/dsp/current/catalog/datasets",
        )],
        visibility: Visibility::Private,
        auto: true,
        requested: true,
    }
}

pub fn reach_authority() -> ReachAuthority {
    ReachAuthority {
        id: "did:web:authority".to_string(),
        nick: "authority".to_string(),
        url: "http://authority".to_string(),
        vc_type: VcTypeConfig::new(vc_types::LEGAL_PERSON, VcFormat::JwtVcJson),
        method: InteractStart::Oid4VP,
        auto: true,
    }
}

/// Access token request a peer sends, as the gatekeeper parses it.
pub fn grant_request() -> GrantRequest {
    let client = Client {
        key: ClientKey::from_jwk(KeyProof::HttpSig, json!({})),
        class_id: Some("agent".to_string()),
        display: None,
    };
    GrantRequest::new_token(
        client,
        vec![ResourceAccess::datasets_of(
            "http://me/dsp/current/catalog/datasets",
        )],
        sent_interaction("g-1").interact_request(),
    )
}

/// Claims of a self-attested credential, before signing.
pub fn vc_claims(kind: &str) -> JwtClaims<VcPayload> {
    serde_json::from_value(json!({
        "@context": ["https://www.w3.org/ns/credentials/v2"],
        "id": format!("urn:vc:{kind}"),
        "type": ["VerifiableCredential", kind],
        "issuer": "did:web:me",
        "credentialSubject": {"id": "did:web:me"}
    }))
    .expect("valid VC claims")
}

/// `claims` as a JWT with a fake signature (`signed`), as the issuer double returns them.
pub fn signed_vc(claims: &JwtClaims<VcPayload>) -> Jwt<VcPayload> {
    let header = json!({"alg": "EdDSA", "typ": "vc+jwt", "kid": "did:web:me#key-1"});
    let jwt = format!(
        "{}.{}.{}",
        encode_url_safe_no_pad(header.to_string()),
        encode_url_safe_no_pad(serde_json::to_string(claims).expect("serializable claims")),
        encode_url_safe_no_pad("signed"),
    );
    Jwt::parse(&jwt).expect("valid JWT")
}

/// A credential as the wallet stores it.
pub fn stored_vc() -> vc::Model {
    vc::Model {
        id: "vc-1".to_string(),
        vc_body: EncodedVc::Jwt("signed.jwt".to_string()),
        vc_type: vc_types::LEGAL_PERSON,
        vc_format: VcFormat::JwtVcJson,
        holder_did: "did:web:me".to_string(),
        issuer_did: "did:web:me".to_string(),
        parsed_document: json!({}),
        valid_until: None,
        added_on: Utc::now(),
    }
}

/// Fake signed `Jwt<VpPayload>` used by mock `VerifierTrait::verify_all` expectations.
pub fn signed_vp() -> Jwt<ymir_vc::vps::VpPayload> {
    let header = json!({"alg": "EdDSA", "typ": "vp+jwt", "cty": "vp", "kid": "did:web:peer#key-1"});
    let claims = json!({
        "@context": ["https://www.w3.org/ns/credentials/v2"],
        "type": ["VerifiablePresentation"],
        "holder": "did:web:peer",
        "verifiableCredential": ["data:application/vc+jwt,header.payload.sig"],
        "iss": "did:web:peer",
        "aud": "http://me/verify",
        "nonce": "nonce"
    });
    let jwt = format!(
        "{}.{}.{}",
        encode_url_safe_no_pad(header.to_string()),
        encode_url_safe_no_pad(claims.to_string()),
        encode_url_safe_no_pad("signed"),
    );
    Jwt::parse(&jwt).expect("valid VP JWT")
}

/// Resolved OID4VP presentation request with the given verifier proof and `response_uri`.
pub fn presentation_request(
    verifier: ymir_oid4vc::verification::VerifierProof,
    response_uri: &str,
) -> ymir_oid4vc::verification::ResolvedRequest {
    let dcql: ymir_oid4vc::verification::DcqlQuery = serde_json::from_value(json!({
        "credentials": [{
            "id": "cred-1",
            "format": "jwt_vc_json",
            "meta": { "type_values": [["VerifiableCredential"]] }
        }]
    }))
    .expect("valid DCQL query");
    let request = ymir_oid4vc::verification::AuthorizationRequest {
        client_id: response_uri.to_string(),
        response_uri: response_uri.to_string(),
        nonce: "nonce".to_string(),
        state: Some("state-1".to_string()),
        dcql_query: dcql,
    };
    ymir_oid4vc::verification::ResolvedRequest { request, verifier }
}
