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

//! `/admin/api/me` session introspection and development vs production CORS policy tests.

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use bff::{AppContext, BffModule};
use serde_json::Value;
use ymir_core::client::ClientTrait;
use ymir_core::utils::http_client;
use ymir_module_loader::service_module::ServiceModuleTrait;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::support::fixtures::{gateway_config, gateway_config_with, serve};
use crate::support::mocks::StubTokenValidator;

/// `GET /admin/api/me` returns `root: true` and `/admin` for a root caller.
#[tokio::test]
async fn me_returns_root_user_profile_for_root_bearer() {
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let ctx = Arc::new(AppContext::new(gateway_config(8080), Some(validator)));
    let (_, router) = BffModule::new(ctx).http().unwrap();
    let port = serve(router).await;

    let mut headers = HeaderMap::new();
    headers.insert("Authorization", "Bearer valid-jwt-token".parse().unwrap());
    let resp = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/me"),
            Some(headers),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["userId"], "user-admin-123");
    assert_eq!(body["role"], "/admin");
    assert_eq!(body["root"], true);
}

/// `GET /admin/api/me` returns `root: false`, username, email and tenant role for `/admin/orgA`.
#[tokio::test]
async fn me_returns_non_root_profile_for_tenant_bearer() {
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let ctx = Arc::new(AppContext::new(gateway_config(8080), Some(validator)));
    let (_, router) = BffModule::new(ctx).http().unwrap();
    let port = serve(router).await;

    let mut headers = HeaderMap::new();
    headers.insert("Authorization", "Bearer tenant-token".parse().unwrap());
    let resp = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/me"),
            Some(headers),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body: Value = resp.json().await.unwrap();
    assert_eq!(body["userId"], "user-org-a");
    assert_eq!(body["username"], "ana");
    assert_eq!(body["email"], "ana@org-a.es");
    assert_eq!(body["role"], "/admin/orgA");
    assert_eq!(body["root"], false);
}

/// `GET /admin/api/me` rejects missing or invalid tokens with `401 Unauthorized`.
#[tokio::test]
async fn me_rejects_unauthenticated_and_invalid_tokens_with_401() {
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let ctx = Arc::new(AppContext::new(gateway_config(8080), Some(validator)));
    let (_, router) = BffModule::new(ctx).http().unwrap();
    let port = serve(router).await;

    let no_tok = http_client()
        .get(&format!("http://127.0.0.1:{port}/admin/api/me"), None)
        .await
        .unwrap();
    assert_eq!(no_tok.status(), StatusCode::UNAUTHORIZED);

    let mut bad_headers = HeaderMap::new();
    bad_headers.insert("Authorization", "Bearer forged".parse().unwrap());
    let bad_tok = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/me"),
            Some(bad_headers),
        )
        .await
        .unwrap();
    assert_eq!(bad_tok.status(), StatusCode::UNAUTHORIZED);
}

/// Development mode (`is_production = false`) allows wildcard CORS origins for Vite dev workflows.
#[tokio::test]
async fn cors_allows_wildcard_origin_in_development_mode() {
    let ctx = Arc::new(AppContext::new(
        gateway_config_with(8080, false, "v1"),
        None,
    ));
    let (_, router) = BffModule::new(ctx).http().unwrap();
    let port = serve(router).await;

    let mut headers = HeaderMap::new();
    headers.insert("Origin", "http://localhost:5173".parse().unwrap());
    let resp = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/fe-config"),
            Some(headers),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("access-control-allow-origin")
            .and_then(|v| v.to_str().ok()),
        Some("*")
    );
}

/// Production mode (`is_production = true`) restricts CORS strictly to the configured gateway origin.
#[tokio::test]
async fn cors_restricts_allowed_origin_to_gateway_host_in_production_mode() {
    let ctx = Arc::new(AppContext::new(gateway_config_with(8080, true, "v1"), None));
    let (_, router) = BffModule::new(ctx).http().unwrap();
    let port = serve(router).await;

    let mut same_origin = HeaderMap::new();
    same_origin.insert("Origin", "http://127.0.0.1:8080".parse().unwrap());
    let allowed = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/fe-config"),
            Some(same_origin),
        )
        .await
        .unwrap();
    assert_eq!(
        allowed
            .headers()
            .get("access-control-allow-origin")
            .and_then(|v| v.to_str().ok()),
        Some("http://127.0.0.1:8080")
    );

    let mut foreign = HeaderMap::new();
    foreign.insert("Origin", "https://evil.example".parse().unwrap());
    let blocked = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/fe-config"),
            Some(foreign),
        )
        .await
        .unwrap();
    assert!(
        blocked
            .headers()
            .get("access-control-allow-origin")
            .is_none(),
        "foreign origin must not receive Access-Control-Allow-Origin in production"
    );
}
