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

//! `/admin/api/live` WebSocket-to-SSE bridge: Bearer forwarding (no `?token=`), multi-byte UTF-8
//! chunk reassembly, keep-alive comment filtering, and 1 MiB SSE frame cap enforcement.

use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::RawQuery;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use bff::setup::context::AppContext;
use bff::setup::AgentModule;
use bytes::Bytes;
use futures_util::StreamExt;
use tokio::net::TcpStream;
use tokio_tungstenite::client_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::protocol::Message;
use ymir_module_loader::AgentModuleTrait;
use ymir_oauth::token_validator::OauthTokenValidatorTrait;

use crate::support::fixtures::{gateway_config, serve};
use crate::support::mocks::StubTokenValidator;

/// A handshake to `url` with `Authorization: Bearer <token>`.
fn bearer_request(url: String, token: &str) -> Request {
    let mut req = url.into_client_request().unwrap();
    req.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );
    req
}

async fn spawn_bff(upstream: Router) -> u16 {
    let upstream_port = serve(upstream).await;
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
    let ctx = Arc::new(AppContext::new(
        gateway_config(upstream_port),
        Some(validator),
    ));
    let (_, router) = AgentModule::new(ctx).http().unwrap();
    serve(router).await
}

/// Forwards `Authorization: Bearer` to upstream SSE and skips `: keep-alive` comment frames.
#[tokio::test]
async fn live_ws_forwards_bearer_header_to_upstream_sse_and_ignores_keepalive_comments() {
    let captured_auth = Arc::new(Mutex::new(None::<String>));
    let captured_accept = Arc::new(Mutex::new(None::<String>));
    let auth_cl = captured_auth.clone();
    let accept_cl = captured_accept.clone();

    let upstream = Router::new().route(
        "/api/v1/events/stream",
        get(move |headers: HeaderMap| {
            let auth_cl = auth_cl.clone();
            let accept_cl = accept_cl.clone();
            async move {
                *auth_cl.lock().unwrap() = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                *accept_cl.lock().unwrap() = headers
                    .get(header::ACCEPT)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                let chunks = vec![
                    Ok::<Bytes, Infallible>(Bytes::from_static(b": keep-alive\n\n")),
                    Ok(Bytes::from_static(
                        b"event: transfer\ndata: {\"seq\":1}\n\n",
                    )),
                ];
                (
                    [(header::CONTENT_TYPE, "text/event-stream")],
                    Body::from_stream(futures_util::stream::iter(chunks)),
                )
            }
        }),
    );

    let bff_port = spawn_bff(upstream).await;
    let mut req = format!("ws://127.0.0.1:{bff_port}/admin/api/live")
        .into_client_request()
        .unwrap();
    req.headers_mut().insert(
        header::AUTHORIZATION,
        "Bearer valid-jwt-token".parse().unwrap(),
    );
    let tcp = TcpStream::connect(("127.0.0.1", bff_port)).await.unwrap();
    let (mut ws, _) = client_async(req, tcp).await.unwrap();

    let msg = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .expect("timely WS message")
        .expect("frame present")
        .expect("valid WS frame");
    assert_eq!(msg.into_text().unwrap().as_str(), "{\"seq\":1}");
    assert_eq!(
        captured_auth.lock().unwrap().as_deref(),
        Some("Bearer valid-jwt-token")
    );
    assert_eq!(
        captured_accept.lock().unwrap().as_deref(),
        Some("text/event-stream")
    );
}

/// Forwards the caller's `Authorization: Bearer` upstream and keeps the topic filter in the
/// upstream query string.
#[tokio::test]
async fn live_ws_forwards_bearer_and_preserves_topic_filter() {
    let captured = Arc::new(Mutex::new((None::<String>, None::<String>)));
    let cap_cl = captured.clone();

    let upstream = Router::new().route(
        "/api/v1/events/stream",
        get(move |RawQuery(q): RawQuery, headers: HeaderMap| {
            let cap_cl = cap_cl.clone();
            async move {
                let auth = headers
                    .get(header::AUTHORIZATION)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_string);
                *cap_cl.lock().unwrap() = (auth, q);
                let chunks = vec![Ok::<Bytes, Infallible>(Bytes::from_static(
                    b"data: {\"ok\":true}\n\n",
                ))];
                (
                    [(header::CONTENT_TYPE, "text/event-stream")],
                    Body::from_stream(futures_util::stream::iter(chunks)),
                )
            }
        }),
    );

    let bff_port = spawn_bff(upstream).await;
    let url = format!("ws://127.0.0.1:{bff_port}/admin/api/live?topic=transfer_process%3A*");
    let tcp = TcpStream::connect(("127.0.0.1", bff_port)).await.unwrap();
    let (mut ws, _) = client_async(bearer_request(url, "pat_browser123"), tcp)
        .await
        .unwrap();

    let msg = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(msg.into_text().unwrap().as_str(), "{\"ok\":true}");

    let (auth, upstream_query) = captured.lock().unwrap().clone();
    assert_eq!(auth.as_deref(), Some("Bearer pat_browser123"));
    let q = upstream_query.expect("topic query forwarded");
    assert!(q.contains("topic="), "topic filter must be preserved: {q}");
}

/// Reassembles 2-byte (`ó`), 3-byte (`€`), and 4-byte (`🚀`) UTF-8 sequences and `\r\n\r\n`
/// split byte-by-byte across TCP chunks without introducing `U+FFFD` replacement characters.
#[tokio::test]
async fn live_ws_reassembles_multibyte_utf8_and_crlf_split_across_tcp_chunks() {
    let payload = "{\"msg\":\"camión € 🚀\"}";
    let raw_sse = format!("data: {payload}\r\n\r\ndata: {{\"second\":2}}\r\n\r\n");

    let upstream = Router::new().route(
        "/api/v1/events/stream",
        get(move || {
            let bytes = raw_sse.clone().into_bytes();
            async move {
                // Split into 1-byte chunks so every multi-byte UTF-8 character and `\r\n\r\n`
                // boundary is split across separate stream items.
                let byte_chunks: Vec<Result<Bytes, Infallible>> = bytes
                    .into_iter()
                    .map(|b| Ok(Bytes::copy_from_slice(&[b])))
                    .collect();
                (
                    [(header::CONTENT_TYPE, "text/event-stream")],
                    Body::from_stream(futures_util::stream::iter(byte_chunks)),
                )
            }
        }),
    );

    let bff_port = spawn_bff(upstream).await;
    let url = format!("ws://127.0.0.1:{bff_port}/admin/api/live");
    let tcp = TcpStream::connect(("127.0.0.1", bff_port)).await.unwrap();
    let (mut ws, _) = client_async(bearer_request(url, "pat_utf8"), tcp)
        .await
        .unwrap();

    let first = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap();
    assert_eq!(first.as_str(), payload);
    assert!(!first.contains('\u{FFFD}'));

    let second = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .into_text()
        .unwrap();
    assert_eq!(second.as_str(), "{\"second\":2}");
}

/// Closes the WebSocket cleanly when an upstream SSE frame exceeds the 1 MiB safety cap.
#[tokio::test]
async fn live_ws_closes_cleanly_when_single_sse_frame_exceeds_1_mib_cap() {
    let upstream = Router::new().route(
        "/api/v1/events/stream",
        get(|| async move {
            // 16 chunks of 128 KiB without `\n\n` (2 MiB total > 1 MiB cap).
            let big = Bytes::from(vec![b'a'; 128 * 1024]);
            let chunks: Vec<Result<Bytes, Infallible>> = (0..16).map(|_| Ok(big.clone())).collect();
            (
                [(header::CONTENT_TYPE, "text/event-stream")],
                Body::from_stream(futures_util::stream::iter(chunks)),
            )
        }),
    );

    let bff_port = spawn_bff(upstream).await;
    let url = format!("ws://127.0.0.1:{bff_port}/admin/api/live");
    let tcp = TcpStream::connect(("127.0.0.1", bff_port)).await.unwrap();
    let (mut ws, _) = client_async(bearer_request(url, "pat_cap"), tcp)
        .await
        .unwrap();

    let frame = tokio::time::timeout(Duration::from_secs(3), ws.next())
        .await
        .expect("WS closes promptly on 1 MiB overflow");
    assert!(
        matches!(frame, Some(Ok(Message::Close(_))) | None),
        "expected Close frame on oversized SSE frame, got {frame:?}"
    );
}

/// Rejects unauthenticated WebSocket handshakes with `401` and closes immediately if upstream refuses.
#[tokio::test]
async fn live_ws_closes_when_upstream_returns_unauthorized_and_rejects_unauth_upgrade() {
    let upstream = Router::new().route(
        "/api/v1/events/stream",
        get(|| async move { (StatusCode::FORBIDDEN, "denied").into_response() }),
    );
    let bff_port = spawn_bff(upstream).await;

    // 1. No token on WS handshake, or only in the query -> HTTP 401 before upgrade.
    let unauth_url = format!("ws://127.0.0.1:{bff_port}/admin/api/live");
    let tcp = TcpStream::connect(("127.0.0.1", bff_port)).await.unwrap();
    let err = client_async(unauth_url, tcp).await.unwrap_err();
    assert!(
        err.to_string().contains("401"),
        "expected 401 on unauthenticated WS upgrade, got {err}"
    );
    let query_url = format!("ws://127.0.0.1:{bff_port}/admin/api/live?token=pat_ok");
    let tcp = TcpStream::connect(("127.0.0.1", bff_port)).await.unwrap();
    let err = client_async(query_url, tcp).await.unwrap_err();
    assert!(
        err.to_string().contains("401"),
        "a query token is not accepted, got {err}"
    );

    // 2. Valid token at BFF, but upstream SSE returns 403 -> WS closes cleanly.
    let auth_url = format!("ws://127.0.0.1:{bff_port}/admin/api/live");
    let tcp2 = TcpStream::connect(("127.0.0.1", bff_port)).await.unwrap();
    let (mut ws, _) = client_async(bearer_request(auth_url, "pat_ok"), tcp2)
        .await
        .unwrap();
    let closed = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap();
    assert!(matches!(closed, Some(Ok(Message::Close(_))) | None));
}
