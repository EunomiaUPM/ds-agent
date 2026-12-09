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

//! `IdentityStore` router (valid cert inspection, `keep-test`, hot replacement, expired cert and
//! mismatched key rejection) and `KeystoreListener` event-bus reaction tests.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::body::Body;
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use axum::middleware::from_fn_with_state;
use common::test_utils::scopes::TestUsers;
use events::data::repo::{
    MockEventDeadLetterRepo, MockEventDeliveryRepo, MockEventStoreRepo, MockEventSubscriptionRepo,
};
use events::{EventBus, EventEnvelope, RetryPolicy};
use http_body_util::BodyExt;
use keystore::{CertificateInfo, IDENTITY_KEY, IdentityStore, KeystoreListener, ParameterStore};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;
use uuid::Uuid;
use ymir_core::errors::Errors;
use ymir_core::types::secrets::StringHelper;
use ymir_crypto::PemHelper;
use ymir_module_loader::workers::BackgroundWorker;
use ymir_oauth::OauthHttpMiddleware;
use ymir_oauth::token_validator::{MockOauthTokenValidatorTrait, OauthTokenValidatorTrait};
use ymir_vault::fake_vault::FakeVaultService;
use ymir_vault::{VaultService, VaultTrait};

use crate::live_config::MemoryParameterStore;

const PROVIDER_CERT_PEM: &str =
    include_str!("../../../../static/vault/provider/secrets/cert.pem.example");
const PROVIDER_KEY_PEM: &str =
    include_str!("../../../../static/vault/provider/secrets/private_key.pem.example");
const CONSUMER_CERT_PEM: &str =
    include_str!("../../../../static/vault/consumer/secrets/cert.pem.example");
const CONSUMER_KEY_PEM: &str =
    include_str!("../../../../static/vault/consumer/secrets/private_key.pem.example");

/// Self-signed X.509 certificate identical in structure to `PROVIDER_CERT_PEM` with validity
/// `2020-06-28 .. 2021-06-28` (expired).
const EXPIRED_CERT_PEM: &str = "\
-----BEGIN CERTIFICATE-----
MIIDnzCCAoegAwIBAgIURDty13f6OC/ezEcrduHr52YS1ZYwDQYJKoZIhvcNAQELBQAwXzEcMBoG
A1UEAwwTRXVub21pYVByb3ZpZGVyLmNvbTEYMBYGA1UECgwPRXVub21pYVByb3ZpZGVyMQswCQYD
VQQGEwJFUzEYMBYGA1UEYQwPVkFURVMtOTg3NjU0MzIxMB4XDTIwMDYyODIwNDExMVoXDTIxMDYy
ODIwNDExMVowXzEcMBoGA1UEAwwTRXVub21pYVByb3ZpZGVyLmNvbTEYMBYGA1UECgwPRXVub21p
YVByb3ZpZGVyMQswCQYDVQQGEwJFUzEYMBYGA1UEYQwPVkFURVMtOTg3NjU0MzIxMIIBIjANBgkq
hkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAvPUwlErKOABtxymS4TFy/cwf1s81GuMIse2ShKSdtx2/
6Djht/bkduH/p3cUkiSsm7PtTrg/815QPsbwWD6Bfmi89XoWmYMHjIr6CUOuI63bRcOEjEf2zoXB
hrC+GebE+jJNs51PY6t1F0XR315Ks9j+gGK6u0lSIs2JGWXPqTUvBySW8ixNL70chs89r+ftod4C
jH62yhwb3bMVylkN3HbvVAYdEti3QgQypDTM15bJUoS+afVQPdH2V1mp7/aIcaDPHSTmq1HYA81s
Mefof57/DRVALkqpRO5DkhR91/xFjAtB81+JtrHsvs/GgIo7n2Rxz0fRruxVCPZPmUTC2wIDAQAB
o1MwUTAdBgNVHQ4EFgQUn2QMA0QcIt03/Ib+dCM7yyv2G04wHwYDVR0jBBgwFoAUn2QMA0QcIt03
/Ib+dCM7yyv2G04wDwYDVR0TAQH/BAUwAwEB/zANBgkqhkiG9w0BAQsFAAOCAQEAgTCXkNRTqOex
CISvUNkQMz7oXrN/To4FO4FeH/pz8fCgJstBpSn6hIdQ11y3wqUuDUNF69P+dEtn3osJxWK9y3k2
QB0tvk+iFxVVplvyKoIJzbA1Q9rgrD0W3tbxJq+U/k9kI79EkZSjNlZ6h4E0C6w/J7U2/Om2gRRk
bz1a+dExqUO208J5y++840fFVGpqkIvpTSr98v6J1zFAelQCuFp5DqygJg7uZTSTBcEbOAyEz6PY
3X8BwtDGkJCruqedRVVLCaDCGNWg2JkqKJrfy/ym/XtbhugkVe7SjgqYkCK32yVg9MneAK2tUoiM
5VA0eePNgf6QOxSkcbzkUTjnpg==
-----END CERTIFICATE-----";

struct TempVaultDir(std::path::PathBuf);

impl TempVaultDir {
    fn create() -> Self {
        let dir = std::env::temp_dir().join(format!("eunomia-ks-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempVaultDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `IdentityStore` router inspects test certificates, records `keep-test`, replaces with a valid
/// matching cert+key pair (recording `IDENTITY_KEY`), and rejects expired certs, mismatched keys,
/// and non-root callers.
#[tokio::test]
async fn identity_router_inspects_keeps_replaces_and_rejects_expired_or_mismatched_certs() {
    let vault_dir = TempVaultDir::create();
    let vault = Arc::new(VaultService::Fake(FakeVaultService::from_paths(
        &vault_dir.0,
        "db",
    )));
    vault
        .write(
            None,
            "cert",
            &StringHelper::new(PROVIDER_CERT_PEM.trim().to_string()),
        )
        .await
        .unwrap();
    vault
        .write(
            None,
            "priv_key",
            &PemHelper::priv_from_pem(PROVIDER_KEY_PEM.trim()).unwrap(),
        )
        .await
        .unwrap();

    let params: Arc<dyn ParameterStore<Value>> = Arc::new(MemoryParameterStore::default());
    let test_fps = IdentityStore::fingerprints(&[PROVIDER_CERT_PEM]);
    let identity =
        IdentityStore::new(vault, params.clone(), test_fps).with_vault_paths("cert", "priv_key");

    let mut validator = MockOauthTokenValidatorTrait::new();
    validator
        .expect_user_header()
        .return_const(ymir_oauth::USER_TOKEN_HEADER.to_string());
    validator
        .expect_validate_token()
        .returning(|tok| match tok {
            Some("root-tok") => Ok(TestUsers::root()),
            Some("user-tok") => Ok(TestUsers::user("ana", "/admin/upm")),
            _ => Err(Errors::unauthorized("bad token", None)),
        });
    let validator: Arc<dyn OauthTokenValidatorTrait> = Arc::new(validator);
    let router = identity
        .router()
        .route_layer(from_fn_with_state(validator, OauthHttpMiddleware::run));

    // 1. Non-root caller rejected with 403 Forbidden
    let non_root = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/certificate")
                .header(AUTHORIZATION, "Bearer user-tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(non_root.status(), StatusCode::FORBIDDEN);

    // 2. GET /certificate returns test cert metadata (`isTest: true`, `testKept: false`)
    let get_res = router
        .clone()
        .oneshot(
            Request::builder()
                .uri("/certificate")
                .header(AUTHORIZATION, "Bearer root-tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(get_res.status(), StatusCode::OK);
    let info: CertificateInfo =
        serde_json::from_slice(&get_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(info.is_test);
    assert!(!info.test_kept);
    assert_eq!(
        info.organization_identifier.as_deref(),
        Some("VATES-987654321")
    );

    // 3. POST /certificate/keep-test sets `testKept: true`
    let keep_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/certificate/keep-test")
                .header(AUTHORIZATION, "Bearer root-tok")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(keep_res.status(), StatusCode::OK);
    let kept: CertificateInfo =
        serde_json::from_slice(&keep_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(kept.test_kept);

    // 4. PUT /certificate with EXPIRED cert is rejected and does NOT overwrite active cert
    let expired_body = json!({
        "certificate": EXPIRED_CERT_PEM,
        "privateKey": PROVIDER_KEY_PEM,
    });
    let exp_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/certificate")
                .header(AUTHORIZATION, "Bearer root-tok")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&expired_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(exp_res.status().is_client_error());

    // 5. PUT /certificate with MISMATCHED key (Consumer cert + Provider key) is rejected with 400
    let mismatch_body = json!({
        "certificate": CONSUMER_CERT_PEM,
        "privateKey": PROVIDER_KEY_PEM,
    });
    let mis_res = router
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/certificate")
                .header(AUTHORIZATION, "Bearer root-tok")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&mismatch_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mis_res.status(), StatusCode::BAD_REQUEST);

    // 6. PUT /certificate with valid matching pair (Consumer cert + Consumer key) succeeds and
    //    writes `/identity/certificate` system parameter
    let valid_body = json!({
        "certificate": CONSUMER_CERT_PEM,
        "privateKey": CONSUMER_KEY_PEM,
    });
    let ok_res = router
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/certificate")
                .header(AUTHORIZATION, "Bearer root-tok")
                .header(CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&valid_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_res.status(), StatusCode::OK);
    let replaced: CertificateInfo =
        serde_json::from_slice(&ok_res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(!replaced.is_test);
    assert_eq!(
        replaced.organization_identifier.as_deref(),
        Some("VATES-123456789")
    );

    let sys_user = ymir_oauth::acting_as("system");
    let recorded = params
        .read(&sys_user, &keystore::Key::new(IDENTITY_KEY).unwrap())
        .await
        .unwrap();
    assert_eq!(recorded.value["fingerprint"], replaced.fingerprint);
}

fn keystore_envelope(topic_str: &str, key_name: &str) -> EventEnvelope {
    EventEnvelope::new(
        TestUsers::owner("system"),
        topic_str.parse().expect("valid Topic"),
        "ymir-keystore",
        1,
        None,
        json!({ "name": key_name }),
    )
}

/// `KeystoreListener` reacts to `created` and `updated` parameter events matching its watched key,
/// ignores other keys/topics, survives reaction errors without stopping, and exits on cancellation.
#[tokio::test]
async fn keystore_listener_reacts_only_to_matching_parameter_writes_and_survives_errors() {
    let bus = EventBus::new(
        Arc::new(MockEventStoreRepo::new()),
        Arc::new(MockEventSubscriptionRepo::new()),
        Arc::new(MockEventDeliveryRepo::new()),
        Arc::new(MockEventDeadLetterRepo::new()),
        RetryPolicy::default(),
        32,
    );
    let tx = bus.broadcast_sender();
    let hits = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(Notify::new());

    let hits_cl = hits.clone();
    let done_cl = done.clone();
    let listener = KeystoreListener::new("identity-rebind", bus.clone(), IDENTITY_KEY, move || {
        let hits = hits_cl.clone();
        let done = done_cl.clone();
        async move {
            let n = hits.fetch_add(1, Ordering::SeqCst) + 1;
            if n == 1 {
                return Err(Errors::crazy("transient wallet failure", None));
            }
            done.notify_waiters();
            Ok(())
        }
    });

    let cancel = CancellationToken::new();
    let child = cancel.child_token();
    let handle = tokio::spawn(async move { Box::new(listener).run(child).await });
    // Yield once so the listener subscribes to the broadcast channel before publishing.
    tokio::task::yield_now().await;

    // Unrelated key and deleted topic must be ignored.
    let _ = tx.send(keystore_envelope(
        "keystore_parameters:updated",
        "/other/key",
    ));
    let _ = tx.send(keystore_envelope(
        "keystore_parameters:deleted",
        IDENTITY_KEY,
    ));

    // Matching `created` (fails transiently -> worker stays alive) followed by `updated` (succeeds).
    let _ = tx.send(keystore_envelope(
        "keystore_parameters:created",
        IDENTITY_KEY,
    ));
    let _ = tx.send(keystore_envelope(
        "keystore_parameters:updated",
        IDENTITY_KEY,
    ));

    tokio::time::timeout(Duration::from_secs(2), done.notified())
        .await
        .expect("KeystoreListener reacted to both matching parameter writes");
    assert_eq!(hits.load(Ordering::SeqCst), 2);

    cancel.cancel();
    handle.await.unwrap().unwrap();
}
