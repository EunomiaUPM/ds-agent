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

//! Well-known version and OAuth-protected `/rpc/.well-known/*` route tests.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::Map;
use tower::ServiceExt;
use ymir_config::traits::CommonConfigTrait;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::oauth::{RolePath, UserInfo};
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::config::types::min_known_config::MinKnownConfig;
use crate::facades::mates_facade::MockMatesFacadeTrait;
use crate::test_utils::config_fixtures::transfer_config_fixture;
use crate::well_known::WellKnownRoot;

struct TestValidator;

#[async_trait::async_trait]
impl OauthTokenValidatorTrait for TestValidator {
    async fn validate_token<'a>(&self, token: Option<&'a str>) -> Outcome<UserInfo> {
        if token == Some("org-a-token") {
            Ok(UserInfo::new(
                "alice",
                None,
                "/admin/org-a".parse::<RolePath>().unwrap(),
                Map::new(),
            ))
        } else {
            Err(Errors::unauthorized("invalid token", None))
        }
    }
}

/// Public version routes serve `2025-1` (200) and return 404 (never 500) on unknown versions.
#[tokio::test]
async fn unknown_dspace_version_returns_404_not_500() {
    let cfg = MinKnownConfig::from(transfer_config_fixture().common());
    let mates = MockMatesFacadeTrait::new();
    let app =
        WellKnownRoot::get_well_known_router(&cfg, Some(Arc::new(mates)), Arc::new(TestValidator))
            .unwrap();

    let ok_resp = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/.well-known/dspace-version/2025-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);

    let missing_resp = app
        .oneshot(
            Request::builder()
                .uri("/.well-known/dspace-version/2099-9")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(missing_resp.status(), StatusCode::NOT_FOUND);
}

/// `/rpc/.well-known/*` rejects unauthenticated callers with 401 and passes the caller's `UserInfo`.
#[tokio::test]
async fn rpc_well_known_requires_oauth_and_forwards_caller_user_info() {
    let cfg = MinKnownConfig::from(transfer_config_fixture().common());
    let mut mates = MockMatesFacadeTrait::new();
    mates
        .expect_get_mate_by_id()
        .withf(|user, id| {
            user.id() == "alice" && user.role().as_str() == "/admin/org-a" && id == "did:web:peer"
        })
        .returning(|_, id| Err(Errors::missing_resource(id, "not visible", None)));

    let app =
        WellKnownRoot::get_well_known_router(&cfg, Some(Arc::new(mates)), Arc::new(TestValidator))
            .unwrap();

    let unauth = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/rpc/.well-known/dspace-version")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"participant_id":"did:web:peer"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let authed = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/rpc/.well-known/dspace-version")
                .header("authorization", "Bearer org-a-token")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"participant_id":"did:web:peer"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(authed.status(), StatusCode::NOT_FOUND);
}
