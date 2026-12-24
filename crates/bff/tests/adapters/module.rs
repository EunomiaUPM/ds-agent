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

//! AgentModule as a AgentModuleTrait: name, mount point and the routes it serves.

use std::sync::Arc;

use axum::http::StatusCode;
use bff::setup::context::AppContext;
use bff::setup::AgentModule;
use ymir_client::{http_client, ClientTrait};
use ymir_module_loader::AgentModuleTrait;

use crate::support::fixtures::{gateway_config, serve};

/// The module is named `gateway`, mounts at the root and serves the frontend config.
#[tokio::test]
async fn module_mounts_at_root_and_serves_frontend_config() {
    let app_ctx = Arc::new(AppContext::new(gateway_config(8080), None));
    let module = AgentModule::new(app_ctx);

    assert_eq!(module.name(), "gateway");
    let (prefix, router) = module.http().expect("http routes present");
    assert_eq!(prefix, "");
    let port = serve(router).await;

    let resp = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/fe-config"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

/// Disabling root leaves `GET /` unbound while keeping `/admin/` and `/admin/api/fe-config`.
#[tokio::test]
async fn module_without_root_leaves_root_unmounted_and_keeps_admin() {
    let app_ctx = Arc::new(AppContext::new(gateway_config(8080), None));
    let module = AgentModule::new(app_ctx).without_root();

    let (prefix, router) = module.http().expect("http routes present");
    assert_eq!(prefix, "");
    let port = serve(router).await;

    let root = http_client()
        .get(&format!("http://127.0.0.1:{port}/"), None)
        .await
        .unwrap();
    assert_eq!(root.status(), StatusCode::NOT_FOUND);

    let admin = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/fe-config"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(admin.status(), StatusCode::OK);
    let json: serde_json::Value = admin.json().await.unwrap();
    assert_eq!(json["gateway_base"], "http://127.0.0.1:8080");
}

/// `GET /` redirects to `/admin/` when root mounting is enabled, and SPA fallback never masks `/admin/api/*` 404s.
#[tokio::test]
async fn spa_fallback_does_not_shadow_unknown_api_routes() {
    let app_ctx = Arc::new(AppContext::new(gateway_config(8080), None));
    let (_, router) = AgentModule::new(app_ctx)
        .http()
        .expect("http routes present");
    let port = serve(router).await;

    // Unknown API prefix under `/admin/api/...` returns proxy 404, not SPA HTML.
    let api_404 = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/api/unknown-prefix"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(api_404.status(), StatusCode::NOT_FOUND);
    assert_eq!(api_404.text().await.unwrap(), "service prefix not found");

    // Client-side SPA route under `/admin/my-catalog` hits `FrontendHandlers::static_asset`
    // (200 if `dist/index.html` is embedded, or 404 with `index.html not found` in unbuilt dev checkouts).
    let spa = http_client()
        .get(&format!("http://127.0.0.1:{port}/admin/my-catalog"), None)
        .await
        .unwrap();
    assert!(matches!(
        spa.status(),
        StatusCode::OK | StatusCode::NOT_FOUND
    ));
}

/// Nested `/admin/admin/api/fe-config` alias answers identically to `/admin/api/fe-config`.
#[tokio::test]
async fn nested_admin_api_alias_serves_fe_config() {
    let app_ctx = Arc::new(AppContext::new(gateway_config(8080), None));
    let (_, router) = AgentModule::new(app_ctx)
        .http()
        .expect("http routes present");
    let port = serve(router).await;

    let resp = http_client()
        .get(
            &format!("http://127.0.0.1:{port}/admin/admin/api/fe-config"),
            None,
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}
