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

//! One participant: the full `MonolithModule` graph (`EventsModule`, `CatalogAgentModule`,
//! `NegotiationAgentModule`, `TransferAgentModule`, `BffModule`, `KeystoreModule`, `PublicRefsModule`
//! and `WellKnownModule`) composed over its own Postgres database and served on a local port.

use std::path::PathBuf;
use std::sync::{Arc, Once};

use common::config::ApplicationConfig;
use common::facades::AuthPorts;
use common::public_refs::PublicRefsModule;
use common::well_known::WellKnownModule;
use monolith::setup::MonolithModule;
use sea_orm::DatabaseConnection;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use ymir_config::traits::CommonConfigTrait;
use ymir_config::types::{EventNodeIdentity, EventsConfig};
use ymir_core::client::{ClientExt, ClientTrait};
use ymir_core::types::http::HttpBody;
use ymir_core::utils::{bearer_headers, http_client};
use ymir_module_loader::root_context::RootContext;
use ymir_module_loader::seeders::BootPhase;
use ymir_module_loader::service_composer::ServiceComposer;
use ymir_module_loader::workers::WorkerSet;
use ymir_vault::fake_vault::FakeVaultService;
use ymir_vault::global::VaultService;

use super::auth_stub::OwnerValidator;
use super::database::TestDatabase;

/// Options customizing an in-process [`Participant`] instance.
#[derive(Clone)]
pub struct ParticipantOptions {
    pub allow_private_egress: bool,
    pub is_production_gateway: bool,
    /// Opens the native data plane to another control plane.
    pub serve_dataflows: bool,
    /// The caller already holds [`Participant::exclusive_live_config`].
    pub holds_live_config: bool,
}

impl Default for ParticipantOptions {
    fn default() -> Self {
        Self {
            allow_private_egress: true,
            is_production_gateway: false,
            serve_dataflows: false,
            holds_live_config: false,
        }
    }
}

/// A running full-monolith participant; stops serving and drops its throwaway DB when dropped.
pub struct Participant {
    pub did: String,
    /// Unique per run, so participants and runs never share cache keys.
    pub tenant: String,
    pub base_url: String,
    shutdown: CancellationToken,
    db: Option<TestDatabase>,
    vault_dir: PathBuf,
}

/// `AgentLive` is one per process: composing a participant installs it, so tests that read it
/// back keep other participants from composing meanwhile.
static LIVE_CONFIG: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

impl Participant {
    /// Holds off every other participant's composition until dropped.
    pub async fn exclusive_live_config() -> tokio::sync::RwLockWriteGuard<'static, ()> {
        LIVE_CONFIG.write().await
    }

    /// Composes and serves a full monolith participant of `tenant` on `listener`.
    pub async fn start(did: &str, tenant: &str, listener: TcpListener, auth: AuthPorts) -> Self {
        Self::start_with_options(did, tenant, listener, auth, ParticipantOptions::default()).await
    }

    /// Composes and serves a participant with custom security/gateway options.
    pub async fn start_with_options(
        did: &str,
        tenant: &str,
        listener: TcpListener,
        auth: AuthPorts,
        opts: ParticipantOptions,
    ) -> Self {
        let db = TestDatabase::create().await;
        Self::start_on_database(did, tenant, listener, auth, opts, db).await
    }

    /// Composes and serves a participant reusing an existing [`TestDatabase`] (for restart tests).
    pub async fn start_on_database(
        did: &str,
        tenant: &str,
        listener: TcpListener,
        auth: AuthPorts,
        opts: ParticipantOptions,
        db: TestDatabase,
    ) -> Self {
        Self::init_tracing();
        let port = listener.local_addr().unwrap().port();
        let base_url = format!("http://127.0.0.1:{port}");
        let config = Self::application_config(port, &opts);
        let events_config = EventsConfig::default();
        let node_identity = Arc::new(EventNodeIdentity::from_config(
            &events_config,
            "participant-test",
        ));
        node_identity.set_participant_id(Some(did.to_string()));
        let (vault, vault_dir) = Self::isolated_vault();
        let root = RootContext {
            vault: Arc::new(vault),
            db: db.connection.clone(),
            validator: Arc::new(OwnerValidator {
                tenant: tenant.to_string(),
            }),
            events_config,
            node_identity,
        };

        let include_transfer = std::env::var("REDIS_URL").is_ok();
        let _composing = match opts.holds_live_config {
            true => None,
            false => Some(LIVE_CONFIG.read().await),
        };
        let monolith =
            MonolithModule::compose_with_auth_ports(&config, &root, auth.clone(), include_transfer)
                .await
                .expect("compose monolith module");
        let public_refs = PublicRefsModule::new(config.common(), monolith.public_resolvers());
        let well_known = WellKnownModule::new(
            config.common(),
            Some(auth.mates.clone()),
            root.validator.clone(),
        )
        .expect("compose well-known module");

        let composer = ServiceComposer::new()
            .register(monolith)
            .register(public_refs)
            .register(well_known);

        let (before, after): (Vec<_>, Vec<_>) = composer
            .seeders()
            .into_iter()
            .partition(|s| s.phase() == BootPhase::BeforeServe);
        for seeder in before {
            seeder.seed().await.expect("seed before serving");
        }
        let router = composer.http_router();
        let shutdown = CancellationToken::new();
        let stop = shutdown.clone();
        tokio::spawn(async move {
            axum::serve(listener, router)
                .with_graceful_shutdown(stop.cancelled_owned())
                .await
                .unwrap();
        });
        let mut workers = WorkerSet::new(shutdown.clone());
        workers.spawn_all(composer.workers());
        tokio::spawn(async move {
            workers.wait_any().await;
        });
        for seeder in after {
            seeder.seed().await.expect("seed after serving");
        }

        Self {
            did: did.to_string(),
            tenant: tenant.to_string(),
            base_url,
            shutdown,
            db: Some(db),
            vault_dir,
        }
    }

    /// Underlying SeaORM connection to this participant's database.
    pub fn db(&self) -> &DatabaseConnection {
        &self.db.as_ref().expect("database present").connection
    }

    /// Stops serving and extracts the [`TestDatabase`] without dropping it, enabling restart tests.
    pub fn into_database(mut self) -> TestDatabase {
        self.shutdown.cancel();
        self.db.take().expect("database present")
    }

    fn init_tracing() {
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            if std::env::var("RUST_LOG").is_ok() {
                let _ = tracing_subscriber::fmt()
                    .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
                    .with_test_writer()
                    .try_init();
            }
        });
    }

    /// GET `path` as the owner of the participant's tenant.
    pub async fn get(&self, path: &str) -> Value {
        http_client()
            .get_json(&self.url(path), Some(bearer_headers("owner").unwrap()))
            .await
            .unwrap_or_else(|e| panic!("GET {path}: {e:?}"))
    }

    /// GET `path` as the owner, returning `(status, json_or_null)`.
    pub async fn get_raw(&self, path: &str) -> (u16, Value) {
        let response = http_client()
            .get(&self.url(path), Some(bearer_headers("owner").unwrap()))
            .await;
        Self::unpack_response(response, "GET", path).await
    }

    /// POST `body` to `path` as the owner of the participant's tenant.
    pub async fn post(&self, path: &str, body: Value) -> Value {
        http_client()
            .post_json(
                &self.url(path),
                Some(bearer_headers("owner").unwrap()),
                &body,
            )
            .await
            .unwrap_or_else(|e| panic!("POST {path}: {e:?}"))
    }

    /// POST `body` to `path` as the owner, returning `(status, json_or_null)`.
    pub async fn post_raw(&self, path: &str, body: &Value) -> (u16, Value) {
        let response = http_client()
            .post(
                &self.url(path),
                Some(bearer_headers("owner").unwrap()),
                HttpBody::Json(body.clone()),
            )
            .await;
        Self::unpack_response(response, "POST", path).await
    }

    /// PUT `body` to `path` as the owner, returning `(status, json_or_null)`.
    pub async fn put_raw(&self, path: &str, body: &Value) -> (u16, Value) {
        let response = http_client()
            .put(
                &self.url(path),
                Some(bearer_headers("owner").unwrap()),
                HttpBody::Json(body.clone()),
            )
            .await;
        Self::unpack_response(response, "PUT", path).await
    }

    /// DELETE `path` as the owner, returning `(status, json_or_null)`.
    pub async fn delete_raw(&self, path: &str) -> (u16, Value) {
        let response = http_client()
            .delete(
                &self.url(path),
                Some(bearer_headers("owner").unwrap()),
                HttpBody::None,
            )
            .await;
        Self::unpack_response(response, "DELETE", path).await
    }

    /// Marks a seeded agreement `ACTIVE`, as a finalized negotiation would.
    pub async fn activate_agreement(&self, agreement_id: &str) {
        let path = format!("/api/v1/negotiation-agent/agreements/{agreement_id}");
        let (status, body) = self.put_raw(&path, &json!({"state": "ACTIVE"})).await;
        assert_eq!(status, 200, "activate agreement {agreement_id}: {body}");
    }

    /// POST `body` to `path` as the owner, with extra `headers`.
    pub async fn post_with(&self, path: &str, body: Value, headers: &[(&str, &str)]) -> Value {
        let mut map = bearer_headers("owner").unwrap();
        for (name, value) in headers {
            map.insert(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                axum::http::HeaderValue::from_str(value).unwrap(),
            );
        }
        http_client()
            .post_json(&self.url(path), Some(map), &body)
            .await
            .unwrap_or_else(|e| panic!("POST {path}: {e:?}"))
    }

    /// POST a DSP message to `path` as a peer presenting `token`; answers status and body.
    pub async fn post_dsp(&self, path: &str, token: &str, body: &Value) -> (u16, Value) {
        let response = http_client()
            .post(
                &self.url(path),
                Some(bearer_headers(token).unwrap()),
                HttpBody::Json(body.clone()),
            )
            .await;
        Self::unpack_response(response, "POST", path).await
    }

    /// GET `path` as a peer presenting `token`; answers status and body.
    pub async fn get_dsp(&self, path: &str, token: &str) -> (u16, Value) {
        let response = http_client()
            .get(&self.url(path), Some(bearer_headers(token).unwrap()))
            .await;
        Self::unpack_response(response, "GET", path).await
    }

    /// GET `path` without credentials, as a peer reads well-known or `/open/*` documents.
    pub async fn get_unauthenticated(&self, path: &str) -> Value {
        http_client()
            .get_json(&self.url(path), None)
            .await
            .unwrap_or_else(|e| panic!("GET {path}: {e:?}"))
    }

    /// GET `path` without credentials, returning `(status, json_or_null)`.
    pub async fn get_unauthenticated_raw(&self, path: &str) -> (u16, Value) {
        let response = http_client().get(&self.url(path), None).await;
        Self::unpack_response(response, "GET", path).await
    }

    async fn unpack_response(
        result: ymir_core::errors::Outcome<ymir_core::types::http::Response>,
        method: &str,
        path: &str,
    ) -> (u16, Value) {
        match result {
            Ok(response) => {
                let status = response.status().as_u16();
                let text = response.text().await.unwrap_or_default();
                (
                    status,
                    serde_json::from_str(&text).unwrap_or(Value::String(text)),
                )
            }
            Err(ymir_core::errors::Errors::PetitionError { info, reason, .. }) => (
                info.status_code.as_u16(),
                serde_json::from_str(&reason).unwrap_or(Value::String(reason)),
            ),
            Err(e) => panic!("{method} {path}: {e:?}"),
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url)
    }

    fn application_config(port: u16, opts: &ParticipantOptions) -> ApplicationConfig {
        let p_str = port.to_string();
        let common = json!({
            "hosts": {
                "http": {"protocol": "http", "url": "127.0.0.1", "port": p_str, "internal_port": p_str},
                "grpc": null,
                "graphql": null
            },
            "db": {"db_type": "Postgres", "url": "localhost", "port": "5432"},
            "api": {"version": "v1", "openapi_path": "/openapi.json"},
            "connection": {"is_local": true, "is_prod": false, "is_vault_real": false, "has_proxy": false},
            "jwt_secret": "integration-tests"
        });
        let known = Self::known(port);
        let cache = Self::cache_config();
        let raw = json!({
            "monolith": {
                "common": common,
                "cache": cache,
                "extensions": {"serve_dataflows": opts.serve_dataflows},
            },
            "catalog": {
                "common": common,
                "cache": cache,
                "is_datahub": false,
                "policy_templates_folder": null,
                "datahub_host": null,
                "datahub_token": null,
                "ssi_auth": known,
                "contracts": known,
            },
            "contracts": {
                "common": common,
                "ssi_auth": known,
                "catalog": known,
                "is_catalog_datahub": false,
            },
            "transfer": {
                "common": common,
                "cache": cache,
                "contracts": known,
                "catalog": known,
                "ssi_auth": known,
                "is_catalog_datahub": false,
                "proxy_accept_invalid_certs": false,
                "proxy_allow_private_egress": opts.allow_private_egress,
            },
            "ssi_auth": {
                "common_config": common,
                "wallet_config": {
                    "wallet": "Fafnir",
                    "api": {
                        "http": {"protocol": "http", "url": "127.0.0.1", "port": "7001"},
                        "grpc": null,
                        "graphql": null
                    }
                },
                "client_config": {
                    "class_id": "IntegrationParticipant",
                    "display": null
                },
                "oid4vp_service": "V1_0",
                "verify_req_config": {
                    "is_cert_allowed": false,
                    "auto_approve_cert": false,
                    "vcs_requested": ["DataSpaceParticipant"]
                },
                "did_config": {
                    "type": "Jwk"
                },
                "gaia_config": null
            },
            "gateway": {
                "common": common,
                "is_production": opts.is_production_gateway,
                "is_catalog_datahub": false,
                "transfer": known,
                "contracts": known,
                "catalog": known,
                "ssi_auth": known,
            }
        });
        serde_json::from_value(raw).expect("valid ApplicationConfig")
    }

    fn cache_config() -> Value {
        let Ok(url) = std::env::var("REDIS_URL") else {
            return json!({"cache_type": "Noop", "url": "", "port": "", "user": "", "password": ""});
        };
        let rest = url.trim_start_matches("redis://");
        let (auth, host) = rest.rsplit_once('@').unwrap_or(("", rest));
        let (user, password) = auth.split_once(':').unwrap_or(("", auth));
        let (host, port) = host.split_once(':').unwrap_or((host, "6379"));
        json!({"cache_type": "Redis", "url": host, "port": port, "user": user, "password": password})
    }

    fn known(port: u16) -> Value {
        let p_str = port.to_string();
        json!({
            "hosts": {
                "http": {"protocol": "http", "url": "127.0.0.1", "port": p_str, "internal_port": p_str},
                "grpc": null,
                "graphql": null
            },
            "api_version": "v1"
        })
    }

    fn isolated_vault() -> (VaultService, PathBuf) {
        let dir = std::env::temp_dir().join(format!("eunomia-participant-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create temp vault dir");
        (
            VaultService::Fake(FakeVaultService::from_paths(&dir, "db")),
            dir,
        )
    }
}

impl Drop for Participant {
    fn drop(&mut self) {
        self.shutdown.cancel();
        let _ = std::fs::remove_dir_all(&self.vault_dir);
    }
}
