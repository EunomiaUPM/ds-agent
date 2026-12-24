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

//! HttpProxyDispatcher against a local upstream standing in for the catalog agent.

use std::sync::Arc;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, get};
use axum::{Json, Router};
use bff::proxy::HttpProxyDispatcher;
use bff::setup::context::AppContext;
use bff::setup::AgentModule;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use ymir_client::{http_client, ClientTrait};
use ymir_module_loader::AgentModuleTrait;

use crate::support::fixtures::{gateway_config, gateway_config_with, serve};

/// A gateway path is forwarded to the agent's API and the response carries a correlation id.
#[tokio::test]
async fn forwards_gateway_path_to_the_agent_api() {
    let upstream = Router::new().route(
        "/api/v1/catalog-agent/catalogs/items",
        get(|headers: HeaderMap| async move {
            let correlation = headers
                .get("x-correlation-id")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let request_id = headers
                .get("x-request-id")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();

            Json(json!({
                "correlation": correlation,
                "request_id": request_id,
                "status": "proxied_ok"
            }))
        }),
    );
    let port = serve(upstream).await;

    let proxy = HttpProxyDispatcher::new(gateway_config(port));

    let req = Request::builder()
        .uri("http://gateway/api/catalogs/items?page=1")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let resp = proxy
        .proxy_request("catalogs".to_string(), Some("items".to_string()), req)
        .await;
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(resp.headers().contains_key("x-correlation-id"));
}

/// Routes all 25 service prefixes, DSP paths, and `well-known/rpc` through `AgentModule` to the expected upstream paths.
#[tokio::test]
async fn routes_all_service_prefixes_dsp_and_well_known_rpc_to_expected_upstream_paths() {
    let echo_upstream = Router::new().fallback(any(|req: Request| async move {
        Json(json!({
            "path": req.uri().path(),
            "query": req.uri().query(),
        }))
    }));
    let upstream_port = serve(echo_upstream).await;

    let ctx = Arc::new(AppContext::new(gateway_config(upstream_port), None));
    let (_, router) = AgentModule::new(ctx).http().unwrap();
    let bff_port = serve(router).await;
    let base = format!("http://127.0.0.1:{bff_port}/admin/api");

    let cases = [
        ("catalogs", "/api/v1/catalog-agent/catalogs"),
        ("datasets/ds-1", "/api/v1/catalog-agent/datasets/ds-1"),
        ("data-services", "/api/v1/catalog-agent/data-services"),
        ("distributions", "/api/v1/catalog-agent/distributions"),
        ("dataset-series", "/api/v1/catalog-agent/dataset-series"),
        ("agents", "/api/v1/catalog-agent/agents"),
        ("catalog-records", "/api/v1/catalog-agent/catalog-records"),
        ("odrl-policies", "/api/v1/catalog-agent/odrl-policies"),
        ("policy-templates", "/api/v1/catalog-agent/policy-templates"),
        (
            "dataset-offerings",
            "/api/v1/catalog-agent/dataset-offerings",
        ),
        ("datahub", "/api/v1/catalog-agent/datahub"),
        ("peer-catalogs", "/api/v1/catalog-agent/peer-catalogs"),
        (
            "federation/participants",
            "/api/v1/catalog-agent/federation/participants",
        ),
        ("connector/templates", "/api/v1/connector/templates"),
        ("negotiations/neg-1", "/api/v1/negotiation-agent/neg-1"),
        ("transfers/tp-1", "/api/v1/transfer-agent/tp-1"),
        ("dataplane/info", "/api/v1/dataplane/info"),
        ("mates", "/api/v1/mates"),
        ("wallet/did.json", "/api/v1/wallet/did.json"),
        ("vc-request/all", "/api/v1/vc-request/all"),
        ("peer-connection/all", "/api/v1/peer-connection/all"),
        ("onboard/connect", "/api/v1/peer-connection/connect"),
        ("gate/access", "/api/v1/gate/access"),
        ("gaia/notary", "/api/v1/gaia/notary"),
        ("keystore/live", "/api/v1/keystore/live"),
        ("events/subscriptions", "/api/v1/events/subscriptions"),
        ("oauth/token", "/oauth/token"),
        ("auth/token", "/oauth/token"),
        ("well-known/did.json", "/.well-known/did.json"),
        ("v1/keystore/config", "/api/v1/keystore/config"),
        (
            "dsp/current/catalogs/request",
            "/dsp/current/catalog/request",
        ),
        (
            "dsp/current/negotiations/offers",
            "/dsp/current/negotiations/offers",
        ),
        (
            "dsp/current/transfers/start",
            "/dsp/current/transfers/start",
        ),
        ("well-known/rpc/did.json", "/rpc/.well-known/did.json"),
    ];

    for (in_path, expected_upstream) in cases {
        let resp = http_client()
            .get(&format!("{base}/{in_path}?k=v"), None)
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{in_path}");
        let body: Value = resp.json().await.unwrap();
        assert_eq!(body["path"], expected_upstream, "mismatch for {in_path}");
        assert_eq!(body["query"], "k=v", "query lost for {in_path}");
    }
}

/// Uses `get_api_version()` from each target service config while keeping `EventsModule` at `/api/v1/events`.
#[tokio::test]
async fn honors_configured_api_version_across_upstream_services() {
    let echo_upstream = Router::new().fallback(any(|req: Request| async move {
        Json(json!({ "path": req.uri().path() }))
    }));
    let upstream_port = serve(echo_upstream).await;

    let ctx = Arc::new(AppContext::new(
        gateway_config_with(upstream_port, false, "v2"),
        None,
    ));
    let (_, router) = AgentModule::new(ctx).http().unwrap();
    let bff_port = serve(router).await;
    let base = format!("http://127.0.0.1:{bff_port}/admin/api");

    for (in_path, expected) in [
        ("datasets", "/api/v2/catalog-agent/datasets"),
        ("negotiations", "/api/v2/negotiation-agent"),
        ("transfers", "/api/v2/transfer-agent"),
        ("mates", "/api/v2/mates"),
        ("keystore/live", "/api/v2/keystore/live"),
        ("v2/keystore/config", "/api/v2/keystore/config"),
        ("events", "/api/v1/events"),
    ] {
        let resp = http_client()
            .get(&format!("{base}/{in_path}"), None)
            .await
            .unwrap();
        let body: Value = resp.json().await.unwrap();
        assert_eq!(body["path"], expected, "{in_path}");
    }
}

/// Preserves caller `x-correlation-id`, injects `x-request-id`, and strips hop-by-hop headers both ways.
#[tokio::test]
async fn preserves_caller_correlation_id_and_strips_hop_by_hop_headers() {
    let upstream = Router::new().route(
        "/api/v1/catalog-agent/catalogs",
        get(|headers: HeaderMap| async move {
            let body = json!({
                "correlation": headers.get("x-correlation-id").and_then(|v| v.to_str().ok()),
                "has_request_id": headers.contains_key("x-request-id"),
                "has_te": headers.contains_key("te"),
                "has_proxy_auth": headers.contains_key("proxy-authorization"),
            });
            (
                [("proxy-authenticate", "Basic"), ("x-upstream", "kept")],
                Json(body),
            )
                .into_response()
        }),
    );
    let upstream_port = serve(upstream).await;

    let ctx = Arc::new(AppContext::new(gateway_config(upstream_port), None));
    let (_, router) = AgentModule::new(ctx).http().unwrap();
    let bff_port = serve(router).await;

    let mut headers = HeaderMap::new();
    headers.insert(
        "x-correlation-id",
        "urn:uuid:caller-corr-42".parse().unwrap(),
    );
    headers.insert("te", "trailers".parse().unwrap());
    headers.insert("proxy-authorization", "secret".parse().unwrap());

    let resp = http_client()
        .get(
            &format!("http://127.0.0.1:{bff_port}/admin/api/catalogs"),
            Some(headers),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get("x-correlation-id")
            .and_then(|v| v.to_str().ok()),
        Some("urn:uuid:caller-corr-42")
    );
    assert_eq!(
        resp.headers()
            .get("x-upstream")
            .and_then(|v| v.to_str().ok()),
        Some("kept")
    );
    assert!(!resp.headers().contains_key("proxy-authenticate"));

    let json: Value = resp.json().await.unwrap();
    assert_eq!(json["correlation"], "urn:uuid:caller-corr-42");
    assert_eq!(json["has_request_id"], true);
    assert_eq!(json["has_te"], false);
    assert_eq!(json["has_proxy_auth"], false);
}

/// Unknown service prefixes and unknown DSP prefixes return `404 Not Found`.
#[tokio::test]
async fn unknown_service_and_dsp_prefixes_return_404() {
    let ctx = Arc::new(AppContext::new(gateway_config(8080), None));
    let (_, router) = AgentModule::new(ctx).http().unwrap();
    let bff_port = serve(router).await;

    for bad in ["nonexistent/items", "dsp/current/unknown/offers"] {
        let resp = http_client()
            .get(
                &format!("http://127.0.0.1:{bff_port}/admin/api/{bad}"),
                None,
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::NOT_FOUND, "{bad}");
    }
}

/// Unreachable upstream returns `502 Bad Gateway`.
#[tokio::test]
async fn unreachable_upstream_returns_502_bad_gateway() {
    // Bind and drop a socket immediately to obtain an unused closed port.
    let closed_port = {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        l.local_addr().unwrap().port()
    };

    let ctx = Arc::new(AppContext::new(gateway_config(closed_port), None));
    let (_, router) = AgentModule::new(ctx).http().unwrap();
    let req = Request::builder()
        .uri("/admin/api/catalogs")
        .method("GET")
        .body(Body::empty())
        .unwrap();
    let resp = tower::ServiceExt::oneshot(router, req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
}
