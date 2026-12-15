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

//! Anti-SSRF protection on BFF `/did-json/{*url}` and `/federated-catalog/{*url}` routes.

use std::sync::Arc;

use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use bff::{AppContext, BffModule};
use ymir_core::client::ClientTrait;
use ymir_core::utils::http_client;
use ymir_module_loader::service_module::ServiceModuleTrait;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::support::fixtures::{gateway_config, gateway_config_private_egress, serve};
use crate::support::mocks::StubTokenValidator;

/// Authenticated discovery calls targeting loopback, private, IPv6, NAT64, or metadata hosts return 403.
#[tokio::test]
async fn discovery_routes_block_private_loopback_ipv6_and_metadata_ssrf() {
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let app_ctx = Arc::new(AppContext::new(gateway_config(8080), Some(validator)));
    let (_, router) = BffModule::new(app_ctx).http().expect("http routes");
    let port = serve(router).await;
    let base = format!("http://127.0.0.1:{port}");

    let mut headers = HeaderMap::new();
    headers.insert("Authorization", "Bearer valid-jwt-token".parse().unwrap());

    for target in [
        "http%3A%2F%2F127.0.0.1%3A8200",
        "http%3A%2F%2F169.254.169.254",
        "http%3A%2F%2Flocalhost%3A1200",
        "http%3A%2F%2F%5B%3A%3A1%5D%3A8080",
        "http%3A%2F%2F%5B64%3Aff9b%3A%3A7f00%3A1%5D",
    ] {
        let did_resp = http_client()
            .get(
                &format!("{base}/admin/api/did-json/{target}"),
                Some(headers.clone()),
            )
            .await
            .unwrap();
        assert_eq!(did_resp.status(), StatusCode::FORBIDDEN, "{target}");

        let cat_resp = http_client()
            .get(
                &format!("{base}/admin/api/federated-catalog/{target}"),
                Some(headers.clone()),
            )
            .await
            .unwrap();
        assert_eq!(cat_resp.status(), StatusCode::FORBIDDEN, "{target}");
    }
}

/// Discovery routes reject unsupported schemes or malformed target URLs with `400` or `403`.
#[tokio::test]
async fn discovery_routes_reject_malformed_or_non_http_urls() {
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let app_ctx = Arc::new(AppContext::new(gateway_config(8080), Some(validator)));
    let (_, router) = BffModule::new(app_ctx).http().expect("http routes");
    let port = serve(router).await;
    let base = format!("http://127.0.0.1:{port}");

    let mut headers = HeaderMap::new();
    headers.insert("Authorization", "Bearer valid-jwt-token".parse().unwrap());

    let bad = http_client()
        .get(
            &format!("{base}/admin/api/did-json/not-a-valid-url"),
            Some(headers.clone()),
        )
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    let ftp = http_client()
        .get(
            &format!("{base}/admin/api/federated-catalog/ftp%3A%2F%2Fexample.com"),
            Some(headers),
        )
        .await
        .unwrap();
    assert!(
        matches!(
            ftp.status(),
            StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN
        ),
        "unexpected status {}",
        ftp.status()
    );
}

/// Discovery endpoints require an authenticated session (`401 Unauthorized` without Bearer).
#[tokio::test]
async fn discovery_routes_require_authentication() {
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let app_ctx = Arc::new(AppContext::new(gateway_config(8080), Some(validator)));
    let (_, router) = BffModule::new(app_ctx).http().expect("http routes");
    let port = serve(router).await;
    let base = format!("http://127.0.0.1:{port}");

    for route in [
        "did-json/https%3A%2F%2Fpeer.example.org",
        "federated-catalog/https%3A%2F%2Fpeer.example.org",
    ] {
        let resp = http_client()
            .get(&format!("{base}/admin/api/{route}"), None)
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{route}");
    }
}

/// With `discovery_allow_private_egress` on, the federated catalog of a loopback peer is fetched.
#[tokio::test]
async fn private_egress_allows_loopback_federated_catalog() {
    let peer = Router::new().route(
        "/.well-known/federated-catalog",
        get(|| async { Json(serde_json::json!({ "@type": "Catalog" })) }),
    );
    let peer_port = serve(peer).await;

    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let app_ctx = Arc::new(AppContext::new(
        gateway_config_private_egress(8080),
        Some(validator),
    ));
    let (_, router) = BffModule::new(app_ctx).http().expect("http routes");
    let port = serve(router).await;

    let mut headers = HeaderMap::new();
    headers.insert("Authorization", "Bearer valid-jwt-token".parse().unwrap());
    let resp = http_client()
        .get(
            &format!(
                "http://127.0.0.1:{port}/admin/api/federated-catalog/http%3A%2F%2F127.0.0.1%3A{peer_port}"
            ),
            Some(headers),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}
