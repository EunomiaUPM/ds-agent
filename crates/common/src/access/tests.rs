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

//! Access doors over mocked grants, participants, OAuth validator and transfer verifier; TckGrants;
//! the failure map.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{Extensions, StatusCode};
use axum::routing::{get, post};
use axum::Router;
use chrono::Utc;
use tower::ServiceExt;
use ymir_core::errors::Errors;
use ymir_core::errors::Outcome;
use ymir_core::types::access::Visibility;
use ymir_core::types::access::{RolePath, UserInfo};
use ymir_dataspace::entities::participant;
use ymir_dataspace::ParticipantType;
use ymir_gnap::grant_request::access::AccessNeed;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::access::layers::PeerDoor;
use crate::access::{
    Access, Caller, DoorFailure, EntryKind, MockTransferTokenVerifierTrait, TckGrants,
};
use crate::facades::auth::grants::{MockGrantsFacadeTrait, PeerToken, VerifiedPeer};
use crate::facades::auth::participants::MockParticipantsFacadeTrait;
use crate::facades::auth::registry::MockRegistryFacadeTrait;
use crate::facades::auth::AuthPorts;

const PEER: &str = "did:example:peer";
const TCK: &str = "TCK_PARTICIPANT";

fn verified() -> VerifiedPeer {
    VerifiedPeer {
        participant_id: PEER.into(),
        role: RolePath::root(),
        visibility: Visibility::Public,
    }
}

fn mate() -> participant::Model {
    participant::Model {
        participant_id: PEER.into(),
        participant_nick: "peer".into(),
        participant_type: ParticipantType::Agent,
        base_url: "https://peer.example".into(),
        saved_at: Utc::now(),
        last_interaction: Utc::now(),
        extra_fields: serde_json::json!({}),
    }
}

fn ports(grants: MockGrantsFacadeTrait, known_mate: bool) -> AuthPorts {
    let mut participants = MockParticipantsFacadeTrait::new();
    participants
        .expect_get_by_id()
        .returning(move |_, id| match known_mate {
            true => Ok(mate()),
            false => Err(Errors::missing_resource(id, "not a mate")),
        });
    AuthPorts {
        participants: Arc::new(participants),
        grants: Arc::new(grants),
        registry: Arc::new(MockRegistryFacadeTrait::new()),
    }
}

fn grants() -> MockGrantsFacadeTrait {
    let mut grants = MockGrantsFacadeTrait::new();
    grants
        .expect_verify_token()
        .returning(|token| match token.as_str() {
            "good" => Ok(verified()),
            _ => Err(Errors::unauthorized("bad token")),
        });
    grants
}

/// A route behind `access` that answers with the caller the doors left.
fn app(access: Access) -> Router {
    Router::new()
        .route(
            "/",
            get(|caller: Caller| async move {
                match caller {
                    Caller::Peer { peer, mate } => {
                        format!("{} {}", peer.participant_id, mate.is_some())
                    }
                    Caller::User(_) => "user".to_string(),
                    Caller::Transfer { transfer_id } => format!("transfer {transfer_id}"),
                    Caller::DataPlane { id } => format!("dataplane {id}"),
                    Caller::Anonymous => "anonymous".to_string(),
                }
            }),
        )
        .layer(access)
}

async fn call(app: Router, token: Option<&str>) -> (StatusCode, String) {
    let mut request = Request::builder().uri("/");
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = app
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 4096)
        .await
        .unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

/// A verified peer reaches the route with its participant record when it is a mate.
#[tokio::test]
async fn verified_peer_is_the_caller_with_its_mate() {
    let access = Access::peer(&ports(grants(), true));
    assert_eq!(
        call(app(access), Some("good")).await,
        (StatusCode::OK, format!("{PEER} true"))
    );
}

/// An unknown mate does not stop a verified peer.
#[tokio::test]
async fn unknown_mate_still_passes() {
    let access = Access::peer(&ports(grants(), false));
    assert_eq!(
        call(app(access), Some("good")).await,
        (StatusCode::OK, format!("{PEER} false"))
    );
}

/// A missing or rejected token looks like a missing process on DSP, and a 401 on the catalog.
#[tokio::test]
async fn rejected_peers_get_the_status_of_their_entry() {
    let process = Access::peer(&ports(grants(), true));
    assert_eq!(
        call(app(process.clone()), None).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(app(process), Some("bad")).await.0,
        StatusCode::NOT_FOUND
    );
    let catalog = Access::catalog(&ports(grants(), true));
    assert_eq!(
        call(app(catalog), Some("bad")).await.0,
        StatusCode::UNAUTHORIZED
    );
}

/// The TCK's token passes only when the composition wrapped the grants with `TckGrants`.
#[tokio::test]
async fn tck_token_is_the_tck_only_behind_tck_grants() {
    let mut on = ports(grants(), false);
    on.grants = TckGrants::wrap(on.grants, true);
    assert_eq!(
        call(app(Access::peer(&on)), Some(TCK)).await,
        (StatusCode::OK, format!("{TCK} false"))
    );
    let mut off = ports(grants(), false);
    off.grants = TckGrants::wrap(off.grants, false);
    assert_eq!(
        call(app(Access::peer(&off)), Some(TCK)).await.0,
        StatusCode::NOT_FOUND
    );
}

/// TckGrants presents the TCK's id towards the TCK and leaves every other peer to the grants.
#[tokio::test]
async fn tck_grants_presents_the_tck_id_only_to_the_tck() {
    let mut inner = MockGrantsFacadeTrait::new();
    inner
        .expect_held_peer_token()
        .returning(|_, _, _| Ok(Some("real".into())));
    let grants = TckGrants::wrap(Arc::new(inner), true);
    let user = UserInfo::system();
    let need = AccessNeed::of_call("/catalog/request", None, false);
    assert_eq!(
        grants
            .peer_token(&user, TCK.into(), need.clone(), true)
            .await
            .unwrap(),
        PeerToken::Ready(TCK.into())
    );
    assert_eq!(
        grants
            .held_peer_token(&user, PEER.into(), need)
            .await
            .unwrap(),
        Some("real".into())
    );
}

/// Accepts only the token "good", as the system user.
struct GoodTokenOnly;

#[async_trait::async_trait]
impl OauthTokenValidatorTrait for GoodTokenOnly {
    async fn validate_token<'a>(&self, token: Option<&'a str>) -> Outcome<UserInfo> {
        match token {
            Some("good") => Ok(UserInfo::system()),
            _ => Err(Errors::unauthorized("bad token")),
        }
    }
}

/// A user with a valid OAuth token is the caller; a bad token is a 401 with a JSON body.
#[tokio::test]
async fn management_resolves_the_user_or_answers_401() {
    let access = Access::management(Arc::new(GoodTokenOnly));
    let (status, body) = call(app(access.clone()), Some("good")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "user");
    let (status, body) = call(app(access), Some("bad")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(body.contains("\"error\":\"unauthorized\""));
}

/// The transfer token door leaves the transfer as the caller, or the verifier's failure.
#[tokio::test]
async fn transfer_token_door_follows_the_verifier() {
    let mut verifier = MockTransferTokenVerifierTrait::new();
    verifier
        .expect_verify()
        .returning(|parts| match parts.headers.get("authorization") {
            Some(_) => Ok("urn:uuid:t1".parse().unwrap()),
            None => Err(DoorFailure::Identity("missing token".into())),
        });
    let access = Access::transfer_token(Arc::new(verifier));
    assert_eq!(
        call(app(access.clone()), Some("any")).await,
        (StatusCode::OK, "transfer urn:uuid:t1".into())
    );
    assert_eq!(
        call(app(access), None).await,
        (StatusCode::UNAUTHORIZED, "missing token".into())
    );
}

/// A public route has an anonymous caller.
#[tokio::test]
async fn public_caller_is_anonymous() {
    assert_eq!(
        call(app(Access::public()), None).await,
        (StatusCode::OK, "anonymous".into())
    );
}

/// The one map: door x entry -> status, as in the table of the four doors.
#[test]
fn failure_map_follows_the_table() {
    let identity = DoorFailure::Identity(String::new());
    let scope = DoorFailure::Scope(String::new());
    assert_eq!(
        identity.status(EntryKind::Management),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(scope.status(EntryKind::Management), StatusCode::FORBIDDEN);
    assert_eq!(
        identity.status(EntryKind::DspProcess),
        StatusCode::NOT_FOUND
    );
    assert_eq!(scope.status(EntryKind::DspProcess), StatusCode::NOT_FOUND);
    assert_eq!(
        identity.status(EntryKind::DataPlane),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(scope.status(EntryKind::DataPlane), StatusCode::FORBIDDEN);
    assert_eq!(
        DoorFailure::from_error(&Errors::forbidden("no")),
        DoorFailure::Scope(Errors::forbidden("no").to_string())
    );
}

/// The OAuth user counts as the caller when only a bare user is present; with neither, it fails.
#[test]
fn caller_falls_back_to_the_oauth_user() {
    let mut extensions = Extensions::new();
    assert!(Caller::from_extensions(&extensions).is_err());
    extensions.insert(UserInfo::system());
    let caller = Caller::from_extensions(&extensions).unwrap();
    assert!(caller.user().is_ok());
    assert!(caller.peer().is_err());
}

/// Compact `dspace:offer` / `odrl:target` payloads still authorize against the dataset target.
#[tokio::test]
async fn compact_prefixed_negotiation_request_authorizes_against_dataset_target() {
    let mut grants = MockGrantsFacadeTrait::new();
    grants
        .expect_authorize()
        .withf(|token, need| {
            token == "scoped-token" && format!("{need:?}").contains("urn:dataset:compact-42")
        })
        .times(1)
        .returning(|_, _| Ok(verified()));
    let router = Router::new()
        .route(
            "/2025-1/negotiations/request",
            post(|caller: Caller| async move { caller.peer().unwrap().participant_id.clone() }),
        )
        .layer(Access::peer(&ports(grants, true)));

    let payload = serde_json::json!({
        "@context": "https://w3id.org/dspace/2025/1/context.jsonld",
        "@type": "dspace:ContractRequestMessage",
        "dspace:offer": {
            "@id": "urn:offer:1",
            "odrl:target": { "@id": "urn:dataset:compact-42" }
        }
    });
    let req = Request::builder()
        .method("POST")
        .uri("/2025-1/negotiations/request")
        .header("authorization", "Bearer scoped-token")
        .header("content-type", "application/ld+json")
        .body(Body::from(serde_json::to_vec(&payload).unwrap()))
        .unwrap();
    let resp = router.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

/// The offer target is read from unprefixed, compact and expanded forms.
#[test]
fn offer_target_is_read_in_every_form() {
    for body in [
        serde_json::json!({ "offer": { "target": "urn:d:1" } }),
        serde_json::json!({ "dspace:offer": { "odrl:target": { "@id": "urn:d:1" } } }),
        serde_json::json!({ "https://w3id.org/dspace/2025/1/offer":
            { "http://www.w3.org/ns/odrl/2/target": "urn:d:1" } }),
    ] {
        assert_eq!(
            PeerDoor::extract_offer_target(&body).as_deref(),
            Some("urn:d:1")
        );
    }
}
