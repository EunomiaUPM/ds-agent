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

//! Redis Lua and Vault KV2 contract tests: `RedisCatalogCache` cross-instance coherence,
//! `DeliveryTracker::with_redis` 20-way single-shot concurrency, `KafkaLeaseManager::with_redis`
//! multi-replica failover, and `Keystore` secret physical deletion.

use std::sync::Arc;
use std::time::Duration;

use catalog_agent::cache::{CatalogCacheTrait, ProjectionKey, RedisCatalogCache};
use dataplane::proxy::{DeliveryTracker, ReserveOutcome};
use dataplane::relay::lease::{KafkaLeaseManager, LeaseRenewOutcome};
use serde_json::json;
use uuid::Uuid;

use crate::support::dataspace::Dataspace;

async fn redis_conn() -> redis::aio::MultiplexedConnection {
    let url = std::env::var("REDIS_URL").expect("REDIS_URL required");
    redis::Client::open(url)
        .expect("valid REDIS_URL")
        .get_multiplexed_async_connection()
        .await
        .expect("connect to REDIS_URL")
}

/// Two separate `RedisCatalogCache` instances share Lua generation counters and invalidate coherently.
#[tokio::test]
#[ignore = "needs REDIS_URL"]
async fn redis_catalog_cache_lua_generation_coherence_across_two_instances() {
    let replica_a = RedisCatalogCache::new(redis_conn().await);
    let replica_b = RedisCatalogCache::new(redis_conn().await);

    let root = format!("urn:catalog:{}", Uuid::new_v4());
    let gen0 = replica_a.generation().await;
    assert_eq!(replica_b.generation().await, gen0);

    let key0 = ProjectionKey::of("dsp", &root, "public", gen0);
    replica_a
        .put_projection(&key0, &json!({"@type": "Catalog", "v": 1}))
        .await;
    assert_eq!(
        replica_b.get_projection(&key0).await,
        Some(json!({"@type": "Catalog", "v": 1}))
    );

    // Replica B invalidates; Replica A immediately sees bumped generation and misses under new key.
    replica_b.invalidate().await;
    let gen1 = replica_a.generation().await;
    assert!(gen1 > gen0);
    let key1 = ProjectionKey::of("dsp", &root, "public", gen1);
    assert_eq!(replica_a.get_projection(&key1).await, None);
}

/// 20 concurrent `FINITE` slot claims on `DeliveryTracker::with_redis` yield 1 `Reserved` and 19 `Exhausted`.
#[tokio::test]
#[ignore = "needs REDIS_URL"]
async fn redis_delivery_tracker_20_concurrent_finite_claims_allow_exactly_one() {
    let dp_id = format!("urn:dataplane:finite-{}", Uuid::new_v4());
    let mut handles = Vec::with_capacity(20);
    for _ in 0..20 {
        let conn = redis_conn().await;
        let id = dp_id.clone();
        handles.push(tokio::spawn(async move {
            let tracker = Arc::new(DeliveryTracker::with_redis(conn));
            tracker.reserve_finite_slot(&id).await
        }));
    }

    let mut reserved = 0;
    let mut exhausted = 0;
    for h in handles {
        match h.await.unwrap() {
            ReserveOutcome::Reserved => reserved += 1,
            ReserveOutcome::Exhausted => exhausted += 1,
        }
    }
    assert_eq!(reserved, 1, "expected exactly 1 Reserved slot");
    assert_eq!(exhausted, 19, "expected 19 Exhausted concurrent contenders");
}

/// Two `KafkaLeaseManager::with_redis` replicas enforce exclusive ownership, owner-token safety, and TTL failover.
#[tokio::test]
#[ignore = "needs REDIS_URL"]
async fn redis_kafka_lease_manager_exclusivity_renewal_and_expiry_failover() {
    let replica_a = KafkaLeaseManager::with_redis(redis_conn().await)
        .with_replica_id("replica-a")
        .with_ttl_ms(180);
    let replica_b = KafkaLeaseManager::with_redis(redis_conn().await)
        .with_replica_id("replica-b")
        .with_ttl_ms(180);

    let dp_id = format!("urn:dataplane:kafka-{}", Uuid::new_v4());
    let tok_a1 = replica_a.mint_owner_token();
    let tok_b1 = replica_b.mint_owner_token();

    assert!(replica_a.acquire_for(&dp_id, &tok_a1).await);
    assert!(!replica_b.acquire_for(&dp_id, &tok_b1).await);
    assert_eq!(
        replica_b.renew_for(&dp_id, &tok_b1).await,
        LeaseRenewOutcome::LostOwnership
    );
    assert_eq!(
        replica_a.renew_for(&dp_id, &tok_a1).await,
        LeaseRenewOutcome::Renewed
    );

    // Non-owner release by B is a no-op; A retains ownership.
    replica_b.release_for(&dp_id, &tok_b1).await;
    assert_eq!(
        replica_a.renew_for(&dp_id, &tok_a1).await,
        LeaseRenewOutcome::Renewed
    );

    // Let A's 180 ms TTL expire without renewal -> B takes over cleanly, and A's stale release cannot drop B's lease.
    tokio::time::sleep(Duration::from_millis(240)).await;
    assert!(replica_b.acquire_for(&dp_id, &tok_b1).await);
    replica_a.release_for(&dp_id, &tok_a1).await;
    assert_eq!(
        replica_b.renew_for(&dp_id, &tok_b1).await,
        LeaseRenewOutcome::Renewed
    );
    replica_b.release_for(&dp_id, &tok_b1).await;
}

/// 20 concurrent `FINITE` slot claims and multi-replica Kafka leases coordinate on PostgreSQL with zero Redis.
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn postgres_delivery_tracker_and_kafka_lease_coordinate_without_redis() {
    let test_db = crate::support::database::TestDatabase::create().await;
    let db = test_db.connection.clone();

    let dp_id = format!("urn:dataplane:pg-finite-{}", Uuid::new_v4());
    let mut handles = Vec::with_capacity(20);
    for _ in 0..20 {
        let conn = db.clone();
        let id = dp_id.clone();
        handles.push(tokio::spawn(async move {
            let tracker = DeliveryTracker::with_postgres(conn);
            tracker.reserve_finite_slot(&id).await
        }));
    }
    let mut reserved = 0;
    let mut exhausted = 0;
    for h in handles {
        match h.await.unwrap() {
            ReserveOutcome::Reserved => reserved += 1,
            ReserveOutcome::Exhausted => exhausted += 1,
        }
    }
    assert_eq!(reserved, 1);
    assert_eq!(exhausted, 19);

    let replica_a = KafkaLeaseManager::with_postgres(db.clone())
        .with_replica_id("pg-a")
        .with_ttl_ms(180);
    let replica_b = KafkaLeaseManager::with_postgres(db)
        .with_replica_id("pg-b")
        .with_ttl_ms(180);
    let lease_id = format!("urn:dataplane:pg-kafka-{}", Uuid::new_v4());
    let tok_a = replica_a.mint_owner_token();
    let tok_b = replica_b.mint_owner_token();

    assert!(replica_a.acquire_for(&lease_id, &tok_a).await);
    assert!(!replica_b.acquire_for(&lease_id, &tok_b).await);
    tokio::time::sleep(Duration::from_millis(240)).await;
    assert!(replica_b.acquire_for(&lease_id, &tok_b).await);
    replica_b.release_for(&lease_id, &tok_b).await;
}

/// Keystore secret write -> read -> delete physically removes secret material (and exercises real Vault KV2 when `VAULT_ADDR` is set).
#[tokio::test]
#[ignore = "needs DATABASE_URL"]
async fn keystore_secret_lifecycle_deletes_from_backing_store_and_vault_kv2() {
    let ds = Dataspace::start().await;
    let p = &ds.provider;

    let (c_status, created) = p
        .post_raw(
            "/api/v1/keystore/secrets",
            &json!({"key": "/connectors/api_token", "value": "top-secret-value-99"}),
        )
        .await;
    assert_eq!(c_status, 201, "{created}");

    let (r_status, read_back) = p
        .get_raw("/api/v1/keystore/secrets/connectors/api_token")
        .await;
    assert_eq!(r_status, 200);
    assert_eq!(
        read_back["value"], "*****",
        "secret values are masked on read"
    );

    let (d_status, _) = p
        .delete_raw("/api/v1/keystore/secrets/connectors/api_token")
        .await;
    assert_eq!(d_status, 204);

    let (gone_status, _) = p
        .get_raw("/api/v1/keystore/secrets/connectors/api_token")
        .await;
    assert_eq!(gone_status, 404, "deleted secret must return 404");

    // When a real HashiCorp Vault KV2 server is provided in CI (`VAULT_ADDR` + `VAULT_TOKEN`),
    // verify `RealVaultService` write -> read -> delete directly against KV2 as well.
    if std::env::var("VAULT_ADDR").is_ok() && std::env::var("VAULT_TOKEN").is_ok() {
        use ymir_core::types::secrets::StringHelper;
        use ymir_vault::vault_rs::RealVaultService;
        use ymir_vault::VaultTrait;

        let mount = std::env::var("VAULT_MOUNT").unwrap_or_else(|_| "secret".to_string());
        std::env::set_var("VAULT_MOUNT", &mount);
        std::env::set_var("VAULT_PATH", std::env::temp_dir());
        std::env::set_var("VAULT_APP_DB", "db");
        let vault = RealVaultService::new().expect("connect to real Vault KV2 in CI");
        let path = format!("eunomia-ci-test/{}", Uuid::new_v4());
        vault
            .write(
                Some(&mount),
                &path,
                &StringHelper::new("vault-kv2-secret".to_string()),
            )
            .await
            .expect("write KV2");
        let loaded: StringHelper = vault.read(Some(&mount), &path).await.expect("read KV2");
        assert_eq!(loaded.data(), "vault-kv2-secret");
        vault
            .delete(Some(&mount), &path)
            .await
            .expect("physical delete KV2");
        assert!(
            vault
                .read::<StringHelper>(Some(&mount), &path)
                .await
                .is_err(),
            "deleted KV2 secret must be unreadable from Vault"
        );
    }
}
