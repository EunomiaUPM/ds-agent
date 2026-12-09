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

//! `ConfigRouter`: JSON-LD `ApplicationConfig` exposure restricted to root callers.

use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::header::AUTHORIZATION;
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn_with_state;
use common::config::ApplicationConfig;
use common::test_utils::scopes::TestUsers;
use http_body_util::BodyExt;
use keystore::data::config::ConfigPassthroughRepo;
use keystore::http::config::ConfigRouter;
use keystore::services::config::config::ConfigStoreImpl;
use serde_json::{Value, json};
use tower::ServiceExt;
use ymir_core::errors::Errors;
use ymir_oauth::OauthHttpMiddleware;
use ymir_oauth::token_validator::{MockOauthTokenValidatorTrait, OauthTokenValidatorTrait};

fn sample_app_config() -> ApplicationConfig {
    serde_json::from_value(json!({
        "monolith": {
            "common": {
                "hosts": {
                    "http": { "protocol": "http", "url": "localhost", "port": "8080", "internal_port": null },
                    "grpc": null,
                    "graphql": null
                },
                "db": { "db_type": "Postgres", "url": "localhost", "port": "5432" },
                "api": { "version": "v1", "openapi_path": "/openapi.json" },
                "connection": { "is_local": true, "is_prod": false, "is_vault_real": false, "has_proxy": false }
            }
        }
    }))
    .expect("valid ApplicationConfig")
}

fn guarded_config_router() -> Router {
    let svc = Arc::new(ConfigStoreImpl::new(Arc::new(ConfigPassthroughRepo::new(
        Arc::new(sample_app_config()),
    ))));
    let mut validator = MockOauthTokenValidatorTrait::new();
    validator
        .expect_user_header()
        .return_const(ymir_oauth::USER_TOKEN_HEADER.to_string());
    validator
        .expect_validate_token()
        .returning(|tok| match tok {
            Some("root-tok") => Ok(TestUsers::root()),
            Some("tenant-tok") => Ok(TestUsers::user("ana", "/admin/tenant-a")),
            _ => Err(Errors::unauthorized("invalid token", None)),
        });
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(validator);
    ConfigRouter::new(svc)
        .router()
        .route_layer(from_fn_with_state(validator, OauthHttpMiddleware::run))
}

/// Root user reads JSON-LD `ApplicationConfig` (`200 OK`), while non-root and unauthenticated
/// callers receive `403 Forbidden` and `401 Unauthorized`.
#[tokio::test]
async fn config_router_serves_jsonld_to_root_and_rejects_non_root_and_anonymous() {
    let router = guarded_config_router();

    let unauth = router
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    let forbidden = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(AUTHORIZATION, "Bearer tenant-tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    let ok = router
        .oneshot(
            Request::builder()
                .uri("/")
                .header(AUTHORIZATION, "Bearer root-tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok.status(), StatusCode::OK);
    let body_bytes = ok.into_body().collect().await.unwrap().to_bytes();
    let payload: Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(payload["@type"], "ApplicationConfig");
    assert!(payload.get("@context").is_some());
    assert!(payload.get("monolith").is_some());
}
