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

//! HTTP adapter tests for `AuthRouter`: CORS methods (`PUT`/`PATCH`), OAuth protection on internal
//! routes, peer token `200`/`202` responses, and external OID4VP verifier endpoints.

use std::sync::Arc;

use auth::http::AuthRouter;
use axum::body::Body;
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_REQUEST_METHOD, AUTHORIZATION, CONTENT_TYPE,
    ORIGIN, RETRY_AFTER,
};
use axum::http::{Request, StatusCode};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use common_test_utils::scopes::TestUsers;
use tower::ServiceExt;
use ymir_gnap::GrantStatus;
use ymir_oauth::token_validator::MockOauthTokenValidatorTrait;
use ymir_oid4vc::verification::VerificationStatus;

use crate::support::builders::{recv_verification, resource_req, sent_grant};
use crate::support::mocks::Doubles;

fn build_router(d: Doubles) -> axum::Router {
    let core = Arc::new(d.core());
    let mut validator = MockOauthTokenValidatorTrait::new();
    validator
        .expect_user_header()
        .return_const(ymir_core::types::access::USER_TOKEN_HEADER.to_string());
    validator.expect_validate_token().returning(|tok| {
        if tok == Some("ana-token") {
            Ok(TestUsers::user("ana", "/admin/upm"))
        } else {
            Err(ymir_core::errors::Errors::unauthorized("bad token"))
        }
    });
    AuthRouter::new(core, Arc::new(validator), String::new()).router()
}

/// CORS preflight advertises `PUT` and `PATCH` alongside `GET`, `POST`, and `DELETE`, and
/// unauthenticated calls to internal endpoints are rejected with `401`.
#[tokio::test]
async fn cors_allows_put_and_patch_and_internal_routes_enforce_oauth_guard() {
    let router = build_router(Doubles::default());

    let preflight = Request::builder()
        .method("OPTIONS")
        .uri("/api/v1/gate/continue/cont-1")
        .header(ORIGIN, "https://console.example")
        .header(ACCESS_CONTROL_REQUEST_METHOD, "PATCH")
        .body(Body::empty())
        .unwrap();
    let cors_resp = router.clone().oneshot(preflight).await.unwrap();
    let allowed = cors_resp
        .headers()
        .get(ACCESS_CONTROL_ALLOW_METHODS)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    assert!(allowed.contains("PUT"), "CORS must allow PUT: {allowed}");
    assert!(
        allowed.contains("PATCH"),
        "CORS must allow PATCH: {allowed}"
    );

    let unauth = Request::builder()
        .method("GET")
        .uri("/api/v1/mates/all")
        .body(Body::empty())
        .unwrap();
    let unauth_resp = router.oneshot(unauth).await.unwrap();
    assert_eq!(unauth_resp.status(), StatusCode::UNAUTHORIZED);
}

/// `OnboarderRouter` returns `200` with the token when ready, `202` + `Retry-After: 1` when
/// pending, and `VerifierRouter` returns `409 Conflict` when replaying a finished state over HTTP.
#[tokio::test]
async fn peer_token_route_maps_ready_and_pending_and_verifier_route_maps_replay_to_409() {
    let mut d = Doubles::default();
    let encoded_peer = URL_SAFE_NO_PAD.encode("did:web:peer");

    let mut call_num = 0usize;
    d.repos
        .sent_grant
        .expect_get_active_access()
        .returning(move |_, _| {
            call_num += 1;
            if call_num <= 2 {
                let mut g = sent_grant("ana", "/admin/upm", "g-1", true);
                g.status = GrantStatus::Approved;
                g.final_token = Some("ready-gnap-token".to_string());
                Ok(Some(g))
            } else {
                Ok(None)
            }
        });
    d.repos.resource_req.expect_get_by_id().returning(|id| {
        let mut req = resource_req(id);
        req.granted = Some(req.access.clone());
        Ok(req)
    });
    d.repos
        .sent_grant
        .expect_has_open_access()
        .returning(|_, _, _| Ok(true));
    d.repos
        .recv_verification
        .expect_get_by_state()
        .returning(|_| {
            let mut v = recv_verification("g-1", Some("did:web:peer"));
            v.status = VerificationStatus::Verified;
            Ok(v)
        });

    let router = build_router(d);
    let token_body = serde_json::to_vec(&common_access::facades::auth::grants::PeerTokenRequest {
        need: ymir_gnap::grant_request::access::AccessNeed::Catalog {
            base: "http://peer/dsp/current".to_string(),
        },
        requested: true,
    })
    .unwrap();

    // 1. Ready -> 200 OK
    let ready_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/peer-connection/token/{encoded_peer}"))
        .header(AUTHORIZATION, "Bearer ana-token")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(token_body.clone()))
        .unwrap();
    let ready_resp = router.clone().oneshot(ready_req).await.unwrap();
    assert_eq!(ready_resp.status(), StatusCode::OK);

    // 2. Pending -> 202 Accepted + Retry-After: 1
    let pending_req = Request::builder()
        .method("POST")
        .uri(format!("/api/v1/peer-connection/token/{encoded_peer}"))
        .header(AUTHORIZATION, "Bearer ana-token")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(token_body))
        .unwrap();
    let pending_resp = router.clone().oneshot(pending_req).await.unwrap();
    assert_eq!(pending_resp.status(), StatusCode::ACCEPTED);
    assert_eq!(
        pending_resp
            .headers()
            .get(RETRY_AFTER)
            .and_then(|v| v.to_str().ok()),
        Some("1")
    );

    // 3. Replayed OID4VP direct_post form -> 409 Conflict
    let replay_req = Request::builder()
        .method("POST")
        .uri("/api/v1/verifier/verify/state-1")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("vp_token=header.payload.sig"))
        .unwrap();
    let replay_resp = router.oneshot(replay_req).await.unwrap();
    assert_eq!(replay_resp.status(), StatusCode::CONFLICT);
}

/// Following a grant the peer refused answers `403` with the reason in `details`, which the remote
/// facade reads back.
#[tokio::test]
async fn pending_peer_token_route_answers_403_when_the_grant_was_refused() {
    let mut d = Doubles::default();
    d.repos
        .sent_grant
        .expect_get_active_access()
        .returning(|_, _| Ok(None));
    d.repos
        .sent_grant
        .expect_has_open_access()
        .returning(|_, _, _| Ok(false));
    let encoded_peer = URL_SAFE_NO_PAD.encode("did:web:peer");
    let body = serde_json::json!({
        "need": ymir_gnap::grant_request::access::AccessNeed::Catalog {
            base: "http://peer/dsp/current".to_string(),
        }
    });

    let request = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/v1/peer-connection/token/{encoded_peer}/pending"
        ))
        .header(AUTHORIZATION, "Bearer ana-token")
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = build_router(d).oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(body["details"], "did:web:peer did not grant the access");
}
