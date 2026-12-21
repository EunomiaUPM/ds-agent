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

//! `BasicCallbackService` GNAP interaction hash verification and `GrantExpiryWorker` background sweeps.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use auth::services::callback::{BasicCallbackService, CallbackTrait};
use auth::workers::GrantExpiryWorker;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256, Sha384, Sha512};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use ymir_core::errors::Errors;
use ymir_gnap::finish::ApprovedCallbackBody;
use ymir_gnap::grant_request::interact::HashMethod;
use ymir_module_loader::BackgroundWorker;
use ymir_vault::FileVault;

use crate::support::builders::{sent_grant, sent_interaction};
use crate::support::mocks::Doubles;

/// `BasicCallbackService` verifies SHA-256, SHA-384, and SHA-512 GNAP callback hashes and rejects
/// forged hashes or unsupported hash algorithms.
#[test]
fn basic_callback_service_validates_sha256_sha384_sha512_and_rejects_mismatch() {
    let vault = FileVault::new(std::env::temp_dir().join("auth-tests-empty-vault"));
    let svc = BasicCallbackService::new(Arc::new(vault));
    let grant = sent_grant("ana", "/admin/upm", "g-cb", true);
    let raw_input = format!("client-nonce\nas-nonce-1\niref-1\n{}", grant.grant_endpoint);

    for (method, expected_hash) in [
        (
            HashMethod::Sha256,
            URL_SAFE_NO_PAD.encode(Sha256::digest(raw_input.as_bytes())),
        ),
        (
            HashMethod::Sha384,
            URL_SAFE_NO_PAD.encode(Sha384::digest(raw_input.as_bytes())),
        ),
        (
            HashMethod::Sha512,
            URL_SAFE_NO_PAD.encode(Sha512::digest(raw_input.as_bytes())),
        ),
    ] {
        let mut interaction = sent_interaction("g-cb");
        interaction.hash_method = method;
        interaction.as_nonce = Some("as-nonce-1".to_string());
        svc.apply_callback(
            &mut interaction,
            &ApprovedCallbackBody {
                interact_ref: "iref-1".to_string(),
                hash: expected_hash,
            },
        );
        svc.check_callback(&interaction, &grant).unwrap();
    }

    // Tampered hash fails with SecurityError
    let mut bad = sent_interaction("g-cb");
    bad.as_nonce = Some("as-nonce-1".to_string());
    svc.apply_callback(
        &mut bad,
        &ApprovedCallbackBody {
            interact_ref: "iref-1".to_string(),
            hash: "forged-hash".to_string(),
        },
    );
    assert!(matches!(
        svc.check_callback(&bad, &grant),
        Err(Errors::SecurityError { .. })
    ));

    // Unsupported hash method fails with FeatureNotImplError
    let mut unknown = bad;
    unknown.hash_method = HashMethod::Other("md5".to_string());
    assert!(matches!(
        svc.check_callback(&unknown, &grant),
        Err(Errors::FeatureNotImplError { .. })
    ));
}

/// `GrantExpiryWorker` sweeps both received and sent expired grants and stale verifications on tick
/// and stops cleanly when cancelled.
#[tokio::test]
async fn grant_expiry_worker_sweeps_received_and_sent_grants_until_cancelled() {
    let mut d = Doubles::default();
    let recv_sweeps = Arc::new(AtomicUsize::new(0));
    let sent_sweeps = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(Notify::new());

    let r_count = recv_sweeps.clone();
    d.repos
        .recv_grant
        .expect_finalize_expired()
        .returning(move |_| {
            r_count.fetch_add(1, Ordering::SeqCst);
            Ok(1)
        });
    d.repos
        .recv_grant
        .expect_finalize_stale_pending()
        .returning(|_, _| Ok(0));
    d.repos
        .recv_verification
        .expect_expire_stale_pending()
        .returning(|_, _| Ok(0));

    let s_count = sent_sweeps.clone();
    let s_done = done.clone();
    d.repos
        .sent_grant
        .expect_finalize_expired()
        .returning(move |_| {
            if s_count.fetch_add(1, Ordering::SeqCst) + 1 >= 2 {
                s_done.notify_waiters();
            }
            Ok(1)
        });
    d.repos
        .sent_grant
        .expect_finalize_stale_pending()
        .returning(|_, _| Ok(0));
    d.repos
        .sent_verification
        .expect_expire_stale_pending()
        .returning(|_, _| Ok(0));

    let core = Arc::new(d.core());
    let worker =
        GrantExpiryWorker::new(core.clone(), core).with_sweep_interval(Duration::from_millis(20));
    let cancel = CancellationToken::new();
    let child = cancel.child_token();

    let handle = tokio::spawn(async move { Box::new(worker).run(child).await });
    tokio::time::timeout(Duration::from_secs(2), done.notified())
        .await
        .expect("GrantExpiryWorker ran at least 2 sweeps");
    cancel.cancel();
    handle.await.unwrap().unwrap();

    assert!(recv_sweeps.load(Ordering::SeqCst) >= 2);
    assert!(sent_sweeps.load(Ordering::SeqCst) >= 2);
}
