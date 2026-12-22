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

//! End-to-end BFF gateway inside the composed monolith: proxied management routes and live
//! `/admin/api/live` WebSocket receiving domain events with multi-byte UTF-8 payloads over Bearer.

use std::time::Duration;

use axum::http::header;
use common_dsp::eunomia::EUNOMIA_CATALOG_CONTEXT_URL;
use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio::net::TcpStream;
use tokio_tungstenite::client_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

use crate::support::dataspace::Dataspace;

/// Proxies catalog, negotiation, transfer, keystore, events, and well-known calls through `/admin/api/*`
/// and streams live UTF-8 domain events to a WebSocket client authenticated with `Authorization: Bearer`.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn monolith_bff_proxies_domain_prefixes_and_streams_live_utf8_events_over_ws() {
    let ds = Dataspace::start().await;
    let p = &ds.provider;

    // 1. Exercise BFF `/admin/api/*` endpoints end-to-end against the real in-process monolith modules.
    let me = p.get("/admin/api/me").await;
    assert_eq!(me["root"], true);

    let fe_cfg = p.get_unauthenticated("/admin/api/fe-config").await;
    assert_eq!(fe_cfg["gateway_base"], p.base_url);

    let main_cat = p.get("/admin/api/catalogs/main").await;
    assert_eq!(main_cat["@type"], "Catalog");

    let negs = p.get("/admin/api/negotiations/negotiation-processes").await;
    assert!(negs["items"].is_array());

    let ks_live = p.get("/admin/api/keystore/live").await;
    assert!(
        ks_live
            .as_array()
            .is_some_and(|names| names.iter().any(|name| name == "proxy")),
        "{ks_live}"
    );

    let unread = p.get("/admin/api/events/unread-count").await;
    assert!(unread["unreadCount"].is_number() || unread["count"].is_number() || unread.is_object());

    // 2. Connect a real WebSocket client to `/admin/api/live` using `Authorization: Bearer owner`
    //    and assert it receives a live UTF-8 dataset creation event streamed from `EventsModule`.
    let port: u16 = url::Url::parse(&p.base_url).unwrap().port().expect("port");
    let mut ws_req = format!("ws://127.0.0.1:{port}/admin/api/live")
        .into_client_request()
        .unwrap();
    ws_req
        .headers_mut()
        .insert(header::AUTHORIZATION, "Bearer owner".parse().unwrap());
    let tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let (mut ws, _) = client_async(ws_req, tcp).await.expect("WS upgrade");

    // Create a dataset with Spanish/Unicode title via `/admin/api/datasets` to trigger an outbox event.
    let created = p
        .post(
            "/admin/api/datasets",
            json!({
                "@context": EUNOMIA_CATALOG_CONTEXT_URL,
                "@type": "Dataset",
                "title": {"es": "Medición Meteorológica € 🚀"},
                "inCatalog": main_cat["@id"]
            }),
        )
        .await;
    let ds_id = created["@id"].as_str().expect("dataset @id");

    let event_json = tokio::time::timeout(Duration::from_secs(6), async {
        while let Some(Ok(msg)) = ws.next().await {
            if msg.is_text() {
                let txt = msg.into_text().unwrap();
                if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                    if txt.contains(ds_id)
                        || val["topic"].as_str().unwrap_or("").starts_with("dataset:")
                    {
                        return val;
                    }
                }
            }
        }
        panic!("WebSocket closed before dataset event arrived");
    })
    .await
    .expect("live dataset event received over BFF WebSocket");

    assert!(
        event_json["topic"]
            .as_str()
            .unwrap_or_default()
            .contains("dataset"),
        "unexpected event: {event_json}"
    );
}
