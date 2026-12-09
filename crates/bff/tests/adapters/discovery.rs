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
use bff::{AppContext, BffModule};
use ymir_core::client::ClientTrait;
use ymir_core::utils::http_client;
use ymir_module_loader::service_module::ServiceModuleTrait;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::support::fixtures::{gateway_config, serve};
use crate::support::mocks::StubTokenValidator;

/// Authenticated discovery calls targeting loopback, private, or cloud metadata hosts return 403.
#[tokio::test]
async fn discovery_routes_block_private_loopback_and_metadata_ssrf() {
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
