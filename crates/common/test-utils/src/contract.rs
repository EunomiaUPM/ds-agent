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

//! The exam of a contract between agents: the facade of one process and the one over HTTP are
//! asked the same and must answer the same.

use std::fmt::Debug;
use std::sync::Arc;

use axum::middleware::from_fn_with_state;
use axum::Router;
use serde_json::json;
use tokio::net::TcpListener;
use ymir_core::config::address::{ApiAddress, HostConfig, HostSetConfig};
use ymir_core::errors::{Errors, Outcome};
use ymir_oauth::token_validator::{OauthTokenValidatorTrait, SERVICE_TOKEN};
use ymir_oauth::OauthHttpMiddleware;
use ymir_vault::{FileVault, VaultTrait};

use crate::grpc::StubTokenValidator;

/// An agent's real routes on a local port, and what another agent needs to call them.
pub struct ServedAgent {
    pub address: ApiAddress,
    /// Holds the service token [`StubTokenValidator`] takes as the root.
    pub vault: Arc<dyn VaultTrait>,
}

impl ServedAgent {
    /// Serves `routes` under `path`, e.g. `/api/v1/catalog-agent`.
    pub async fn serve(path: &str, routes: Router) -> Self {
        let app = Router::new().nest(path, routes);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let http = HostConfig {
            protocol: "http".to_string(),
            host: "127.0.0.1".to_string(),
            port: Some(port),
            internal_port: Some(port),
        };
        let dir = format!("served-agent-{}-{port}", std::process::id());
        let vault = FileVault::new(std::env::temp_dir().join(dir));
        vault
            .write_value(SERVICE_TOKEN.as_str(), json!({"inner": "root"}))
            .await
            .unwrap();
        Self {
            address: ApiAddress::new(HostSetConfig { http, grpc: None }, "v1"),
            vault: Arc::new(vault),
        }
    }

    /// `routes` behind the management door, for a router whose agent is not in the test.
    pub fn guarded(routes: Router) -> Router {
        let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(StubTokenValidator);
        routes.route_layer(from_fn_with_state(validator, OauthHttpMiddleware::run))
    }
}

/// One question asked to both facades.
pub struct SameAnswer;

impl SameAnswer {
    /// The answer both gave; errors are the same when their HTTP status and code are, and both or
    /// none say the resource is missing.
    #[track_caller]
    pub fn of<T: PartialEq + Debug>(local: Outcome<T>, remote: Outcome<T>) -> Outcome<T> {
        match (&local, &remote) {
            (Ok(here), Ok(there)) => assert_eq!(here, there),
            (Err(here), Err(there)) => {
                let read = |e: &Errors| {
                    let missing = matches!(e, Errors::MissingResourceError { .. });
                    (e.info().status_code, e.info().error_code, missing)
                };
                assert_eq!(read(here), read(there), "{here:?} / {there:?}");
            }
            _ => panic!("local {local:?} / remote {remote:?}"),
        }
        local
    }
}
