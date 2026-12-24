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

//! OauthAuthenticator, RuntimeSecretVault static credential vaulting, and OAuthTokenRefresher
//! singleflight live refresh for HTTP proxy and Kafka OAUTHBEARER.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::routing::post;
use axum::{Form, Json, Router};
use chrono::Utc;
use connector_api::{
    ApiKeyLocation, AuthenticationConfig, ConnectorInstanceDto, ConnectorMetadata, HttpSpec,
    InteractionConfig, KeystoreLookup, MockConnectorInstanceFacadeTrait, OAuthGrantType,
    ProtocolSpec, PullLifecycle, TemplateVecString, TokenExpireAction,
};
use dataplane::data::sea_orm::orm::dataplane_transfers;
use dataplane::engine::dataplane_drivers::authentication::oauth::*;
use dataplane::engine::dataplane_drivers::authentication::OAuthTokenRefresher;
use dataplane::engine::dataplane_drivers::DriverAuthenticatorTrait;
use dataplane::engine::dataplane_manager::dataplane_runtime::{
    DataplaneRuntime, DeliveryPolicy, ResolvedAuthCredentials, RuntimeSecretVault,
};
use dataplane::entities::dataplane_transfers::{
    DataplaneTransferDto, InteractionMode, TransferRole, TransferState,
};
use dataplane::relay::OAuthBearerConsumerContext;
use dataplane::services::dataplane_transfers::MockDataplaneTransferServiceTrait;
use rdkafka::client::ClientContext;
use serde_json::{json, Value};
use urn::Urn;
use ymir_core::errors::{Errors, Outcome};
use ymir_core::types::access::Visibility;
use ymir_core::types::access::{RolePath, UserInfo};
use ymir_keystore::entities::Metadata;
use ymir_keystore::entities::PrefixFilter;
use ymir_keystore::entities::Version;
use ymir_keystore::entities::{EditSecretCommand, NewSecretCommand};
use ymir_keystore::{Key, SecretEntry, SecretStoreTrait, SecretValue};

use crate::support::fixtures::{
    bearer_context, consumer_context, oauth2_context, oauth2_password_context, plain_secret,
};

#[derive(Default)]
struct MemorySecretStore {
    entries: Mutex<HashMap<String, Value>>,
}

impl MemorySecretStore {
    fn raw_map(&self) -> HashMap<String, Value> {
        self.entries.lock().unwrap().clone()
    }

    fn build_entry(user: &UserInfo, key: Key, val: Value) -> SecretEntry {
        let now = Utc::now();
        SecretEntry {
            metadata: Metadata {
                user_id: user.id().to_string(),
                key,
                version: Version::INITIAL,
                created_at: now,
                updated_at: now,
                created_by: user.id().to_string(),
                updated_by: user.id().to_string(),
                deleted_at: None,
                description: None,
            },
            value: SecretValue::new(val),
        }
    }
}

#[async_trait::async_trait]
impl SecretStoreTrait for MemorySecretStore {
    async fn create(&self, user: &UserInfo, cmd: &NewSecretCommand) -> Outcome<SecretEntry> {
        let val = cmd.value.expose().clone();
        self.entries
            .lock()
            .unwrap()
            .insert(cmd.key.as_str().to_string(), val.clone());
        Ok(Self::build_entry(user, cmd.key.clone(), val))
    }

    async fn read(&self, user: &UserInfo, key: &Key) -> Outcome<SecretEntry> {
        let val = self
            .entries
            .lock()
            .unwrap()
            .get(key.as_str())
            .cloned()
            .ok_or_else(|| Errors::missing_resource(key.as_str(), "secret not found"))?;
        Ok(Self::build_entry(user, key.clone(), val))
    }

    async fn update(
        &self,
        _user: &UserInfo,
        key: &Key,
        cmd: &EditSecretCommand,
    ) -> Outcome<Version> {
        self.entries
            .lock()
            .unwrap()
            .insert(key.as_str().to_string(), cmd.value.expose().clone());
        Ok(cmd.expected_version.next())
    }

    async fn upsert(&self, _user: &UserInfo, key: &Key, val: SecretValue) -> Outcome<()> {
        self.entries
            .lock()
            .unwrap()
            .insert(key.as_str().to_string(), val.expose().clone());
        Ok(())
    }

    async fn delete(&self, _user: &UserInfo, key: &Key) -> Outcome<()> {
        self.entries.lock().unwrap().remove(key.as_str());
        Ok(())
    }

    async fn list(&self, user: &UserInfo, filter: &PrefixFilter) -> Outcome<Vec<Metadata>> {
        let prefix = filter.prefix.as_deref().unwrap_or("");
        let map = self.entries.lock().unwrap();
        let mut out = Vec::new();
        for (k, v) in map.iter() {
            if k.starts_with(prefix) {
                out.push(Self::build_entry(user, Key::new(k).unwrap(), v.clone()).metadata);
            }
        }
        Ok(out)
    }

    async fn batch(&self, user: &UserInfo, keys: &[Key]) -> Outcome<Vec<SecretEntry>> {
        let map = self.entries.lock().unwrap();
        let mut out = Vec::new();
        for k in keys {
            if let Some(v) = map.get(k.as_str()) {
                out.push(Self::build_entry(user, k.clone(), v.clone()));
            }
        }
        Ok(out)
    }
}

struct StoreBackedLookup {
    store: Arc<MemorySecretStore>,
}

#[async_trait::async_trait]
impl KeystoreLookup for StoreBackedLookup {
    async fn get_parameter(&self, _user_id: &str, _key: &str) -> Option<Value> {
        None
    }

    async fn get_secret(&self, user_id: &str, key: &str) -> Option<Value> {
        let k = Key::new(key).ok()?;
        let u = ymir_oauth::acting_as(user_id);
        self.store
            .read(&u, &k)
            .await
            .ok()
            .map(|e| e.value.expose().clone())
    }
}

/// A connector configured with another auth type is rejected.
#[tokio::test]
async fn returns_error_for_wrong_auth_type() {
    let ctx = bearer_context("token").await;
    let result = OauthAuthenticator::default().authenticate(&ctx).await;
    assert!(result.is_err());
}

/// A context without connector instance is rejected.
#[tokio::test]
async fn returns_error_without_connector() {
    let ctx = consumer_context().await;
    let result = OauthAuthenticator::default().authenticate(&ctx).await;
    assert!(result.is_err());
}

/// Validates graceful failure when the token URL is unreachable (client_credentials).
#[tokio::test]
async fn returns_error_when_token_url_unreachable_client_credentials() {
    let ctx = oauth2_context("http://127.0.0.1:1", "client-id", "secret").await;
    let result = OauthAuthenticator::default().authenticate(&ctx).await;
    assert!(result.is_err());
}

/// Validates graceful failure when the token URL is unreachable (password grant).
#[tokio::test]
async fn returns_error_when_token_url_unreachable_password_grant() {
    let ctx =
        oauth2_password_context("http://127.0.0.1:1", "client-id", "secret", "user", "pass").await;
    let result = OauthAuthenticator::default().authenticate(&ctx).await;
    assert!(result.is_err());
}

/// Blocks loopback and cloud metadata token URLs by default when `proxy_allow_private_egress` is false.
#[tokio::test]
async fn blocks_private_and_metadata_token_urls_by_default() {
    for blocked in [
        "http://169.254.169.254/latest/meta-data/iam/security-credentials/",
        "http://127.0.0.1:8080/oauth/token",
        "http://[64:ff9b::a9fe:a9fe]/oauth/token",
    ] {
        let ctx = oauth2_context(blocked, "client-id", "secret").await;
        let err = OauthAuthenticator::default()
            .authenticate(&ctx)
            .await
            .unwrap_err();
        assert!(
            err.reason().contains("blocked"),
            "expected SSRF block for {blocked}, got {}",
            err.reason()
        );
    }
}

/// Static credentials (`BearerToken`, `ApiKey`, `BasicAuth`) are vaulted under `/runtime/<id>/...`
/// leaving zero plaintext secrets in `flow_control`, and `cleanup` deletes all of them.
#[tokio::test]
async fn runtime_secret_vault_exports_static_credentials_and_cleans_up_on_termination() {
    let store = Arc::new(MemorySecretStore::default());
    let vault = RuntimeSecretVault::new(store.as_ref(), "tenant-1");
    let dp_id = "urn:dataplane-transfer:vault-static-1";

    for (label, raw_secret, creds) in [
        (
            "bearer",
            "super-secret-bearer-123",
            ResolvedAuthCredentials::BearerToken {
                token: "super-secret-bearer-123".to_string(),
            },
        ),
        (
            "apikey",
            "super-secret-apikey-456",
            ResolvedAuthCredentials::ApiKey {
                key: "X-Api-Key".to_string(),
                value: "super-secret-apikey-456".to_string(),
                location: ApiKeyLocation::Header,
            },
        ),
        (
            "basic",
            "super-secret-basic-789",
            ResolvedAuthCredentials::BasicAuth {
                username: "alice".to_string(),
                password: "super-secret-basic-789".to_string(),
            },
        ),
    ] {
        let rt = DataplaneRuntime {
            auth: creds.clone(),
            subscription: Value::Null,
            unsubscription: Value::Null,
            delivery_policy: DeliveryPolicy::default(),
        };
        let exported = vault.export(&rt, dp_id).await.unwrap();
        let serialized = serde_json::to_string(&exported).unwrap();
        assert!(
            !serialized.contains(raw_secret),
            "{label}: exported flow_control must never contain plaintext secret: {serialized}"
        );
        assert!(
            serialized.contains("__RUNTIME_SECRET_"),
            "{label}: exported flow_control must store placeholder: {serialized}"
        );

        let round_trip = vault.resolve(exported).await;
        assert_eq!(
            serde_json::to_value(&round_trip.auth).unwrap(),
            serde_json::to_value(&creds).unwrap()
        );
    }

    assert!(!store.raw_map().is_empty());
    vault.cleanup(dp_id).await.unwrap();
    assert!(
        store.raw_map().is_empty(),
        "cleanup must remove all /runtime/<id>/* secrets"
    );
}

#[derive(Clone)]
struct MockIdpState {
    calls: Arc<AtomicUsize>,
}

async fn mock_idp_token_handler(
    State(state): State<MockIdpState>,
    Form(form): Form<HashMap<String, String>>,
) -> (axum::http::StatusCode, Json<Value>) {
    let call_idx = state.calls.fetch_add(1, Ordering::SeqCst) + 1;
    assert_eq!(form.get("client_id").map(String::as_str), Some("dp-client"));
    assert_eq!(
        form.get("client_secret").map(String::as_str),
        Some("vault-client-secret")
    );
    match form.get("grant_type").map(String::as_str) {
        Some("refresh_token") => {
            assert_eq!(
                form.get("refresh_token").map(String::as_str),
                Some("rt-initial")
            );
            // Omit `refresh_token` in refresh response to verify preservation of `existing_refresh`.
            (
                axum::http::StatusCode::OK,
                Json(json!({
                    "access_token": format!("refreshed-token-{call_idx}"),
                    "token_type": "Bearer",
                    "expires_in": 120
                })),
            )
        }
        Some("password") => {
            assert_eq!(
                form.get("password").map(String::as_str),
                Some("vault-user-pass")
            );
            (
                axum::http::StatusCode::OK,
                Json(json!({
                    "access_token": format!("initial-token-{call_idx}"),
                    "token_type": "Bearer",
                    "expires_in": 3,
                    "refresh_token": "rt-initial"
                })),
            )
        }
        _ => (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({"error": "unsupported_grant_type"})),
        ),
    }
}

/// Resolves `{{__RUNTIME_SECRET_{...}__}}` in OAuth2 secrets, preserves `refresh_token` when omitted
/// by the IdP, deduplicates concurrent refreshes (*singleflight*), and refreshes Kafka `OAUTHBEARER`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn oauth_keystore_resolution_refresh_preservation_singleflight_and_kafka_callback() {
    let calls = Arc::new(AtomicUsize::new(0));
    let idp_app = Router::new()
        .route("/oauth/token", post(mock_idp_token_handler))
        .with_state(MockIdpState {
            calls: calls.clone(),
        });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, idp_app).await.unwrap();
    });
    let token_url = format!("http://{addr}/oauth/token");

    let store = Arc::new(MemorySecretStore::default());
    let owner_user = ymir_oauth::acting_as("tenant-1");
    store
        .upsert(
            &owner_user,
            &Key::new("/oauth/client_secret").unwrap(),
            SecretValue::new(json!("vault-client-secret")),
        )
        .await
        .unwrap();
    store
        .upsert(
            &owner_user,
            &Key::new("/oauth/user_pass").unwrap(),
            SecretValue::new(json!("vault-user-pass")),
        )
        .await
        .unwrap();
    let lookup: Arc<dyn KeystoreLookup> = Arc::new(StoreBackedLookup {
        store: store.clone(),
    });

    let conn_urn = Urn::from_str("urn:connector-instance:oauth-1").unwrap();
    let connector = ConnectorInstanceDto {
        id: conn_urn.clone(),
        user_id: "tenant-1".to_string(),
        metadata: ConnectorMetadata {
            name: Some("oauth-tpl".into()),
            author: None,
            description: None,
            version: Some("1.0".into()),
            created_at: None,
        },
        authentication_config: AuthenticationConfig::OAuth2 {
            grant_type: OAuthGrantType::Password {
                username: "alice".to_string(),
                password: plain_secret("{{__RUNTIME_SECRET_{/oauth/user_pass}__}}"),
            },
            token_url,
            client_id: "dp-client".to_string(),
            client_secret: plain_secret("{{__RUNTIME_SECRET_{/oauth/client_secret}__}}"),
            scopes: TemplateVecString::Value(vec!["read".into()]),
            on_token_expire: TokenExpireAction::RefreshOrRefetch,
        },
        interaction: InteractionConfig::Pull(PullLifecycle {
            lifetime: Default::default(),
            max_retries: None,
            policy_cache_ttl_secs: None,
            data_access: ProtocolSpec::Http(HttpSpec {
                url_template: "https://api.example.com/data".into(),
                method: TemplateVecString::Value(vec!["GET".into()]),
                headers: None,
                body_template: None,
            }),
        }),
        distribution_id: Urn::from_str("urn:distribution:1").unwrap(),
    };

    let authenticator = OauthAuthenticator::new(Some(lookup.clone()));
    let initial = authenticator
        .obtain_credentials(&connector, None, true, false)
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let expired_initial = match initial {
        ResolvedAuthCredentials::OAuth2 {
            access_token,
            token_type,
            refresh_token,
            ..
        } => {
            assert_eq!(access_token, "initial-token-1");
            assert_eq!(refresh_token.as_deref(), Some("rt-initial"));
            ResolvedAuthCredentials::OAuth2 {
                access_token,
                token_type,
                expires_at: Some(1),
                refresh_token,
            }
        }
        other => panic!("expected OAuth2, got {other:?}"),
    };

    let dp_urn = Urn::from_str("urn:dataplane-transfer:oauth-live-1").unwrap();
    let vault = RuntimeSecretVault::new(store.as_ref(), "tenant-1");
    let initial_exported = vault
        .export(
            &DataplaneRuntime {
                auth: expired_initial,
                subscription: Value::Null,
                unsubscription: Value::Null,
                delivery_policy: DeliveryPolicy::default(),
            },
            dp_urn.as_ref(),
        )
        .await
        .unwrap();

    let shared_dto = Arc::new(Mutex::new(DataplaneTransferDto {
        inner: dataplane_transfers::Model {
            user_id: "tenant-1".to_string(),
            user_role: RolePath::root(),
            visibility: Visibility::Private,
            id: dp_urn.to_string(),
            transfer_process_id: "urn:transfer-process:oauth-live-1".to_string(),
            role: TransferRole::Provider,
            interaction_mode: InteractionMode::Pull,
            state: TransferState::Started,
            connector_instance_id: Some(conn_urn.to_string()),
            ingress_config: json!("NoOp"),
            egress_config: json!("NoOp"),
            flow_control: Some(serde_json::to_value(&initial_exported).unwrap()),
            created_at: Utc::now().into(),
            updated_at: None,
        },
        fields: Default::default(),
        logs: vec![],
    }));

    let mut transfer_svc = MockDataplaneTransferServiceTrait::new();
    let get_state = shared_dto.clone();
    transfer_svc
        .expect_get_one()
        .returning(move |_, _| Ok(get_state.lock().unwrap().clone()));
    let edit_state = shared_dto.clone();
    transfer_svc.expect_edit().returning(move |_, _, cmd| {
        let mut guard = edit_state.lock().unwrap();
        if let Some(fc) = &cmd.flow_control {
            guard.inner.flow_control = Some(fc.clone());
        }
        Ok(guard.clone())
    });

    let mut conn_facade = MockConnectorInstanceFacadeTrait::new();
    let conn_clone = connector.clone();
    conn_facade
        .expect_get_instance_by_id()
        .returning(move |_| Ok(Some(conn_clone.clone())));

    let refresher = Arc::new(
        OAuthTokenRefresher::new(Arc::new(transfer_svc), Arc::new(conn_facade))
            .with_keystore(lookup)
            .with_secret_store(store.clone())
            .with_allow_private_egress(true),
    );

    // Fire 10 concurrent refreshes: singleflight must coalesce them into 1 IdP refresh call!
    let mut handles = Vec::new();
    for _ in 0..10 {
        let r = refresher.clone();
        let u = dp_urn.clone();
        handles.push(tokio::spawn(async move {
            r.refresh(&u, Some("initial-token-1"), false).await.unwrap()
        }));
    }
    for h in handles {
        let creds = h.await.unwrap();
        match creds {
            ResolvedAuthCredentials::OAuth2 {
                access_token,
                refresh_token,
                ..
            } => {
                assert_eq!(access_token, "refreshed-token-2");
                assert_eq!(
                    refresh_token.as_deref(),
                    Some("rt-initial"),
                    "refresh_token must be preserved when omitted by IdP"
                );
            }
            other => panic!("expected OAuth2, got {other:?}"),
        }
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        2,
        "10 concurrent refreshes must make only 1 IdP refresh call"
    );

    let stored_fc = shared_dto
        .lock()
        .unwrap()
        .inner
        .flow_control
        .clone()
        .unwrap()
        .to_string();
    assert!(
        !stored_fc.contains("refreshed-token-2") && !stored_fc.contains("rt-initial"),
        "persisted flow_control must contain only vault placeholders: {stored_fc}"
    );

    // Also verify Kafka OAuthBearerConsumerContext refreshes live when its initial token is expired.
    // Force persisted flow_control back to expired so generate_oauth_token exercises a real refresh.
    {
        let mut guard = shared_dto.lock().unwrap();
        let mut fc_val = guard.inner.flow_control.clone().unwrap();
        fc_val["auth"]["expires_at"] = json!(1);
        guard.inner.flow_control = Some(fc_val);
    }
    let kafka_ctx = OAuthBearerConsumerContext::new(
        "stale-kafka-token".to_string(),
        Some(1_000),
        Some(dp_urn),
        Some(refresher),
    );
    let generated = tokio::task::spawn_blocking(move || {
        kafka_ctx
            .generate_oauth_token(None)
            .map_err(|e| e.to_string())
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(generated.token, "refreshed-token-3");
    assert_eq!(calls.load(Ordering::SeqCst), 3);
}
