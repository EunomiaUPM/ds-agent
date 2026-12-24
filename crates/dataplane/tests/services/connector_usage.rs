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

//! What a catalog in another process learns of the transfers using a connector instance.

use std::sync::Arc;

use axum::Router;
use common_dsp::routes::dataplane::connector_instances;
use connector_api::{ActiveTransferGuard, ActiveTransferRemoteGuard, MockActiveTransferGuard};
use dataplane::http::connector_usage::ConnectorUsageRouter;
use urn::Urn;
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_vault::FileVault;

fn instance() -> Urn {
    "urn:connector-instance:1".parse().unwrap()
}

/// The guard of a catalog whose transfer agent listens on `port`; without a service token.
fn remote(port: u16) -> ActiveTransferRemoteGuard {
    let http = HostConfig {
        protocol: "http".to_string(),
        host: "127.0.0.1".to_string(),
        port: Some(port),
        internal_port: None,
    };
    let transfer = ApiAddress::new(HostSetConfig { http, grpc: None }, "v1");
    let vault = FileVault::new(std::env::temp_dir().join("dataplane-tests-empty-vault"));
    ActiveTransferRemoteGuard::new(&transfer, Arc::new(vault))
}

/// The remote guard reads the count the dataplane answers.
#[tokio::test]
async fn the_remote_guard_reads_the_count() {
    let mut guard = MockActiveTransferGuard::new();
    guard
        .expect_count_active_transfers()
        .withf(|id| *id == instance())
        .times(1)
        .returning(|_| Ok(2));
    let prefix = format!(
        "/api/v1/transfer-agent/dataplane{}",
        connector_instances::PREFIX
    );
    let app = Router::new().nest(&prefix, ConnectorUsageRouter::new(Arc::new(guard)).router());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let active = remote(port)
        .count_active_transfers(&instance())
        .await
        .unwrap();
    assert_eq!(active, 2);
}

/// A transfer agent without an answer is an error, never zero transfers.
#[tokio::test]
async fn no_answer_is_not_zero() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, Router::new()).await.unwrap() });

    assert!(remote(port)
        .count_active_transfers(&instance())
        .await
        .is_err());
}
