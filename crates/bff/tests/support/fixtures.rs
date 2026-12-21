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

//! Gateway configuration and a local HTTP server to proxy to.

use axum::Router;
use bff::config::{GatewayConfig, GatewaySettings, GatewayUpstreams};
use tokio::net::TcpListener;
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_module_loader::config::ConnectionConfig;

/// Gateway config whose four upstream agents all point at `127.0.0.1:upstream_port`.
pub fn gateway_config(upstream_port: u16) -> GatewaySettings {
    gateway_config_with(upstream_port, false, "v1")
}

/// Customizable gateway config for testing production CORS and custom API versions.
pub fn gateway_config_with(
    upstream_port: u16,
    is_production: bool,
    api_version: &str,
) -> GatewaySettings {
    settings(upstream_port, is_production, api_version, false)
}

/// Gateway config like `gateway_config` whose discovery may reach loopback and private peers.
pub fn gateway_config_private_egress(upstream_port: u16) -> GatewaySettings {
    settings(upstream_port, false, "v1", true)
}

fn settings(
    upstream_port: u16,
    is_production: bool,
    api_version: &str,
    allow_private_egress: bool,
) -> GatewaySettings {
    let upstreams = GatewayUpstreams::all_at(&local(upstream_port, api_version));
    let gateway = GatewayConfig::new(Some(upstreams), allow_private_egress);
    let connection = ConnectionConfig {
        is_prod: is_production,
        has_proxy: false,
    };
    GatewaySettings::new(&local(8080, api_version), &connection, &gateway)
}

/// `http://127.0.0.1:port`, with `api_version`.
fn local(port: u16, api_version: &str) -> ApiAddress {
    let http = HostConfig {
        protocol: "http".to_string(),
        host: "127.0.0.1".to_string(),
        port: Some(port),
        internal_port: Some(port),
    };
    ApiAddress::new(HostSetConfig { http, grpc: None }, api_version)
}

/// Serves `router` on a random local port and returns that port.
pub async fn serve(router: Router) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    port
}
