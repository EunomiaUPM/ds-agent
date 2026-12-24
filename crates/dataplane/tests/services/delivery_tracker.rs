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

//! Pluggable `DeliveryTracker` and `KafkaLeaseManager` backends, plus `NoopCache` L1 operation.

use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use dataplane::cache::L1DataplaneTransferCache;
use dataplane::data::sea_orm::orm::dataplane_transfers;
use dataplane::entities::dataplane_transfers::{
    DataplaneRole, DataplaneTransferDto, InteractionMode, TransferState,
};
use dataplane::proxy::{DeliveryTracker, MockDeliveryTrackerBackendTrait, ReserveOutcome};
use dataplane::relay::{KafkaLeaseManager, LeaseRenewOutcome, MockLeaseBackendTrait};
use serde_json::json;
use urn::Urn;
use ymir_cache::entity::{EntityCacheTrait, NoopCache};

/// `FINITE` slot state machine: reserve once, release while in-flight, never reopen once completed.
#[tokio::test]
async fn finite_slot_lifecycle_and_retry_counter_honor_contract() {
    let tracker = DeliveryTracker::in_memory();
    let dp = "urn:dataplane-transfer:finite-1";

    assert_eq!(
        tracker.reserve_finite_slot(dp).await,
        ReserveOutcome::Reserved
    );
    assert_eq!(
        tracker.reserve_finite_slot(dp).await,
        ReserveOutcome::Exhausted
    );

    // Releasing an in-flight slot allows a retry.
    tracker.release_finite_slot(dp).await;
    assert_eq!(
        tracker.reserve_finite_slot(dp).await,
        ReserveOutcome::Reserved
    );

    // Completing returns true once and permanently locks the slot against release/reserve.
    assert!(tracker.complete_finite_slot(dp).await);
    assert!(!tracker.complete_finite_slot(dp).await);
    tracker.release_finite_slot(dp).await;
    assert_eq!(
        tracker.reserve_finite_slot(dp).await,
        ReserveOutcome::Exhausted
    );

    // Retry budget resets after `record_success`.
    let retry_dp = "urn:dataplane-transfer:infinite-1";
    assert!(!tracker.record_transient_failure(retry_dp, 1).await);
    tracker.record_success(retry_dp).await;
    assert!(!tracker.record_transient_failure(retry_dp, 1).await);
    assert!(tracker.record_transient_failure(retry_dp, 1).await);
}

/// Custom async backends disable sync shortcuts so streaming EOF uses the async completion task.
#[tokio::test]
async fn custom_async_tracker_and_lease_backends_delegate_cleanly() {
    let mut tracker_backend = MockDeliveryTrackerBackendTrait::new();
    tracker_backend
        .expect_try_complete_finite_slot_sync()
        .returning(|_| None);
    tracker_backend
        .expect_try_release_finite_slot_sync()
        .returning(|_| false);
    tracker_backend
        .expect_reserve_finite_slot()
        .times(1)
        .withf(|id| id == "dp-pg-1")
        .returning(|_| ReserveOutcome::Reserved);
    let tracker = DeliveryTracker::with_backend(Arc::new(tracker_backend));
    assert_eq!(tracker.try_complete_finite_slot_sync("dp-pg-1"), None);
    assert!(!tracker.try_release_finite_slot_sync("dp-pg-1"));
    assert_eq!(
        tracker.reserve_finite_slot("dp-pg-1").await,
        ReserveOutcome::Reserved
    );

    let mut lease_backend = MockLeaseBackendTrait::new();
    lease_backend
        .expect_acquire()
        .times(1)
        .returning(|_, _, _| true);
    lease_backend
        .expect_renew()
        .times(1)
        .returning(|_, _, _| LeaseRenewOutcome::BackendError);
    lease_backend.expect_release().times(1).returning(|_, _| ());

    let lease = KafkaLeaseManager::with_backend(Arc::new(lease_backend)).with_replica_id("r1");
    let token = lease.mint_owner_token();
    assert!(lease.acquire_for("dp-kafka-1", &token).await);
    assert_eq!(
        lease.renew_for("dp-kafka-1", &token).await,
        LeaseRenewOutcome::BackendError
    );
    lease.release_for("dp-kafka-1", &token).await;
}

/// `L1DataplaneTransferCache<NoopCache>` serves L1 hits and evicts cleanly without Redis.
#[tokio::test]
async fn l1_transfer_cache_over_noop_runs_without_redis() {
    let cache = L1DataplaneTransferCache::with_ttl(NoopCache::new(), Duration::from_secs(10));
    let id = Urn::from_str("urn:dataplane-transfer:noop-1").unwrap();
    let dto = DataplaneTransferDto {
        inner: dataplane_transfers::Model {
            id: id.to_string(),
            user_id: "tenant-1".into(),
            user_role: ymir_core::types::access::RolePath::root(),
            visibility: ymir_core::types::access::Visibility::Private,
            transfer_process_id: "urn:transfer-process:noop-tp-1".into(),
            role: DataplaneRole::Provider,
            interaction_mode: InteractionMode::Pull,
            state: TransferState::Started,
            connector_instance_id: None,
            ingress_config: json!({}),
            egress_config: json!({}),
            flow_control: None,
            created_at: chrono::Utc::now().fixed_offset(),
            updated_at: None,
        },
        fields: Default::default(),
        logs: Vec::new(),
    };

    assert!(cache.get_single(&id).await.unwrap().is_none());
    cache
        .set_main("process:urn:transfer-process:noop-tp-1", &id, &dto)
        .await
        .unwrap();
    assert_eq!(
        cache.get_single(&id).await.unwrap().unwrap().inner.id,
        id.to_string()
    );
    assert!(cache
        .get_main("process:urn:transfer-process:noop-tp-1")
        .await
        .unwrap()
        .is_some());

    cache.delete_single(&id).await.unwrap();
    assert!(cache.get_single(&id).await.unwrap().is_none());
}
