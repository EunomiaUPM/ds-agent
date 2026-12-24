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

//! AgentClient against a stub agent: the token it carries and how a 404 reads.

use std::sync::Arc;

use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, put};
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_core::errors::Errors;
use ymir_oauth::token_validator::SERVICE_TOKEN;
use ymir_vault::{FileVault, VaultTrait};

use super::AgentClient;

/// The authorization header it came with.
async fn echo(headers: HeaderMap) -> Json<Value> {
    let token = headers.get("authorization").and_then(|v| v.to_str().ok());
    Json(json!({ "token": token }))
}

/// Refuses with its own code, as an agent does.
async fn refuse() -> (StatusCode, Json<Value>) {
    let said = json!({"message": "In use", "error_code": 4952, "details": "2 transfers"});
    (StatusCode::CONFLICT, Json(said))
}

async fn store(Path(id): Path<String>, Json(_): Json<Value>) -> StatusCode {
    match id.as_str() {
        "1" => StatusCode::NO_CONTENT,
        "broken" => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::NOT_FOUND,
    }
}

fn vault(name: &str) -> Arc<dyn VaultTrait> {
    let dir = format!("agent-client-{name}-{}", std::process::id());
    Arc::new(FileVault::new(std::env::temp_dir().join(dir)))
}

/// A client of a stub agent that serves `/things` under its own prefix.
async fn client(vault: Arc<dyn VaultTrait>) -> AgentClient {
    let things = Router::new()
        .route("/echo", get(echo))
        .route("/refused", get(refuse))
        .route("/things/{id}", put(store));
    let app = Router::new().nest("/api/v1/stub-agent", things);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = Some(listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let http = HostConfig {
        protocol: "http".to_string(),
        host: "127.0.0.1".to_string(),
        port,
        internal_port: port,
    };
    let agent = ApiAddress::new(HostSetConfig { http, grpc: None }, "v1");
    AgentClient::new(&agent, "/stub-agent", vault)
}

/// The service token of the vault goes in every call; without one, the call goes bare.
#[tokio::test]
async fn calls_carry_the_service_token() {
    let bare = client(vault("bare")).await;
    let answer: Value = bare.get("/echo").await.unwrap();
    assert_eq!(answer["token"], Value::Null);

    let vault = vault("token");
    vault
        .write_value(SERVICE_TOKEN.as_str(), json!({"inner": "secret-token"}))
        .await
        .unwrap();
    let answer: Value = client(vault).await.get("/echo").await.unwrap();
    assert_eq!(answer["token"], "Bearer secret-token");
}

/// A 404 is a missing resource, or `None` for whoever asks whether there is one.
#[tokio::test]
async fn a_404_is_a_missing_resource() {
    let client = client(vault("missing")).await;
    let got = client.get::<Value>("/nothing").await;
    assert!(matches!(got, Err(Errors::MissingResourceError { .. })));
    assert!(client.find::<Value>("/nothing").await.unwrap().is_none());
    let put = client.put("/things/2", &json!({})).await;
    assert!(matches!(put, Err(Errors::MissingResourceError { .. })));
}

/// An answer without a body is enough for a PUT; any other failure stays a failed call.
#[tokio::test]
async fn a_put_only_needs_a_success() {
    let client = client(vault("put")).await;
    client.put("/things/1", &json!({})).await.unwrap();
    let broken = client.put("/things/broken", &json!({})).await.unwrap_err();
    assert_eq!(broken.info().status_code, StatusCode::BAD_GATEWAY);
}

/// A refusal keeps the status, the code and the reason of the agent that gave it.
#[tokio::test]
async fn a_refusal_is_handed_on_as_it_came() {
    let client = client(vault("refused")).await;
    let refused = client.get::<Value>("/refused").await.unwrap_err();
    assert_eq!(refused.info().status_code, StatusCode::CONFLICT);
    assert_eq!(refused.info().error_code, 4952);
    assert_eq!(refused.reason(), "2 transfers");
}
