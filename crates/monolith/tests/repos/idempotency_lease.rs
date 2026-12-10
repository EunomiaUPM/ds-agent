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

//! `PostgresIdempotencyStore` over a real database: an unanswered claim holds its key only for
//! the claim lease, while an answered one keeps it for the full TTL.

use std::time::Duration;

use common::flow::{
    ClaimOutcome, IdempotencyKey, IdempotencyRecord, IdempotencyStoreTrait,
    PostgresIdempotencyStore,
};
use serde_json::json;

use crate::support::database::TestDatabase;

/// A crashed claim stops blocking retries once its lease runs out; an answer outlives the lease.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn unanswered_claim_expires_after_lease_but_answer_does_not() {
    let db = TestDatabase::create().await;
    let store = PostgresIdempotencyStore::new(db.connection.clone(), "lease-test")
        .with_claim_lease(Duration::from_secs(1));
    let crashed = IdempotencyKey::new("crashed");

    let first = store
        .try_claim_idempotency_record(crashed.clone(), [1; 32], None)
        .await
        .unwrap();
    assert!(
        matches!(first, ClaimOutcome::Claimed(_)),
        "first claim wins"
    );
    let retry = store
        .try_claim_idempotency_record(crashed.clone(), [1; 32], None)
        .await
        .unwrap();
    assert!(
        matches!(retry, ClaimOutcome::Existing(_)),
        "retry inside the lease sees the claim"
    );

    tokio::time::sleep(Duration::from_millis(1500)).await;
    let late = store
        .try_claim_idempotency_record(crashed.clone(), [1; 32], None)
        .await
        .unwrap();
    assert!(
        matches!(late, ClaimOutcome::Claimed(_)),
        "retry after the lease takes the key over"
    );

    let answered = IdempotencyKey::new("answered");
    let ClaimOutcome::Claimed(record) = store
        .try_claim_idempotency_record(answered.clone(), [2; 32], None)
        .await
        .unwrap()
    else {
        panic!("fresh key must be claimed");
    };
    store
        .put_idempotency_record(IdempotencyRecord {
            response: Some(json!({"ok": true})),
            process_version_after: Some(1),
            ..record
        })
        .await
        .unwrap();

    tokio::time::sleep(Duration::from_millis(1500)).await;
    let stored = store.get_idempotency_record(&answered).await.unwrap();
    assert!(
        stored.is_some_and(|r| r.response.is_some()),
        "answered key survives the lease"
    );
}
