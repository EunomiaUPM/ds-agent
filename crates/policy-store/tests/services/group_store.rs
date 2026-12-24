//! Tests for `InMemoryPolicyGroupStore`, `CachedPolicyGroupStore`, and `PolicyGroupCacheBuilder`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use policy_spi::compiled::{CompiledPolicy, CustomEnginePlan};
use policy_spi::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, ContextPart, NewCompiledPolicyGroup, PolicyFamily,
    PolicyGroupStatus, UseReservationOutcome,
};
use policy_spi::odrl::PolicyKind;
use policy_spi::services::group_store::{MockPolicyGroupStoreTrait, PolicyGroupStoreTrait};
use policy_store::{
    CachedPolicyGroupStore, InMemoryPolicyGroupStore, PolicyGroupCacheBuilder,
    PolicyStoreMigrations,
};
use urn::Urn;
use ymir_cache::entity::{
    CacheBackend, CacheConfig, EntityCacheTrait, LookupCacheTrait, NoopCache,
};
use ymir_core::errors::{Errors, Outcome};

fn sample_plan(id: &str, limit: Option<u64>, counts: bool) -> Arc<CompiledPolicy> {
    Arc::new(CompiledPolicy::for_engine(CustomEnginePlan {
        id: id.to_string(),
        engine: "eunomia-odrl/v1".into(),
        kind: PolicyKind::Agreement,
        per_access: counts,
        required_parts: if counts {
            vec![ContextPart::Usage]
        } else {
            vec![ContextPart::Clock]
        },
        state_keys: if counts {
            vec!["uses".into()]
        } else {
            Vec::new()
        },
        usage_limit: limit,
        fixed_valid_until: None,
        commitments: Vec::new(),
        payload: serde_json::json!({"ok": true}),
    }))
}

fn new_group(group_id: &str, limit: Option<u64>, counts: bool) -> NewCompiledPolicyGroup {
    let plan = sample_plan("urn:agreement:test", limit, counts);
    let runtime_state = NewCompiledPolicyGroup::initial_runtime_state(std::slice::from_ref(&plan));
    NewCompiledPolicyGroup {
        group_id: group_id.to_string(),
        family: PolicyFamily::Contract,
        status: PolicyGroupStatus::Active,
        assigner: Some("did:web:provider".into()),
        assignee: Some("did:web:consumer".into()),
        signed_at: Some(Utc::now()),
        valid_from: None,
        valid_until: None,
        runtime_state,
        policies: vec![CompiledPolicyItem {
            seq: 0,
            source_id: "urn:agreement:test".into(),
            engine: plan.engine().to_string(),
            plan,
        }],
    }
}

#[derive(Clone, Default)]
struct RecordingCache {
    items: Arc<Mutex<HashMap<Urn, CompiledPolicyGroup>>>,
    fail: Arc<AtomicBool>,
}

#[async_trait::async_trait]
impl LookupCacheTrait<CompiledPolicyGroup> for RecordingCache {
    async fn get_by_relation(
        &self,
        _parent_name: &str,
        _parent_id: &Urn,
        _limit: Option<u64>,
        _page: Option<u64>,
    ) -> Outcome<Vec<CompiledPolicyGroup>> {
        Ok(Vec::new())
    }

    async fn add_to_relation(
        &self,
        _parent_name: &str,
        _parent_id: &Urn,
        _child_id: &Urn,
        _score: f64,
    ) -> Outcome<()> {
        Ok(())
    }

    async fn remove_from_relation(
        &self,
        _parent_name: &str,
        _parent_id: &Urn,
        _child_id: &Urn,
    ) -> Outcome<()> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl EntityCacheTrait<CompiledPolicyGroup> for RecordingCache {
    async fn get_single(&self, id: &Urn) -> Outcome<Option<CompiledPolicyGroup>> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(Errors::crazy("simulated redis outage"));
        }
        Ok(self.items.lock().unwrap().get(id).cloned())
    }

    async fn set_single(&self, id: &Urn, model: &CompiledPolicyGroup) -> Outcome<()> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(Errors::crazy("simulated redis outage"));
        }
        self.items.lock().unwrap().insert(id.clone(), model.clone());
        Ok(())
    }

    async fn delete_single(&self, id: &Urn) -> Outcome<()> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(Errors::crazy("simulated redis outage"));
        }
        self.items.lock().unwrap().remove(id);
        Ok(())
    }

    async fn get_main(&self, _key: &str) -> Outcome<Option<CompiledPolicyGroup>> {
        Ok(None)
    }

    async fn set_main(&self, _key: &str, _id: &Urn, _model: &CompiledPolicyGroup) -> Outcome<()> {
        Ok(())
    }

    async fn delete_main(&self, _key: &str) -> Outcome<()> {
        Ok(())
    }

    async fn get_collection(
        &self,
        _limit: Option<u64>,
        _page: Option<u64>,
    ) -> Outcome<Vec<CompiledPolicyGroup>> {
        Ok(Vec::new())
    }

    async fn add_to_collection(&self, _id: &Urn, _score: f64) -> Outcome<()> {
        Ok(())
    }

    async fn remove_from_collection(&self, _id: &Urn) -> Outcome<()> {
        Ok(())
    }

    async fn get_batch(&self, _ids: &[Urn]) -> Outcome<Vec<CompiledPolicyGroup>> {
        Ok(Vec::new())
    }
}

/// Migrations list exposes the `compiled_policy_groups` and `compiled_policies` migration.
#[test]
fn migrations_are_registered() {
    assert_eq!(PolicyStoreMigrations::all().len(), 1);
}

/// Saving a group orders its items by `seq` and increments `version` on replacement.
#[tokio::test]
async fn putting_and_reading_group_orders_compiled_plans_and_bumps_version() {
    let store = InMemoryPolicyGroupStore::new();
    let mut cmd = new_group("agreement:urn:1", Some(5), true);
    let second = CompiledPolicyItem {
        seq: 2,
        source_id: "urn:clause:2".into(),
        engine: "eunomia-odrl/v1".into(),
        plan: sample_plan("urn:clause:2", None, false),
    };
    let first = CompiledPolicyItem {
        seq: 1,
        source_id: "urn:clause:1".into(),
        engine: "eunomia-odrl/v1".into(),
        plan: sample_plan("urn:clause:1", None, false),
    };
    cmd.policies = vec![second, first];

    let created = store.put_group(&cmd).await.unwrap();
    assert_eq!(created.version, 1);
    assert_eq!(created.policies[0].seq, 1);
    assert_eq!(created.policies[1].seq, 2);

    let updated = store.put_group(&cmd).await.unwrap();
    assert_eq!(updated.version, 2);
}

/// Reserving bounded uses transitions the group to `FULFILLED` on the final permitted use.
#[tokio::test]
async fn reserving_uses_reaches_fulfilled_and_blocks_further_reservations() {
    let store = InMemoryPolicyGroupStore::new();
    store
        .put_group(&new_group("agreement:urn:2", Some(2), true))
        .await
        .unwrap();

    let first = store.reserve_use("agreement:urn:2", Some(2)).await.unwrap();
    assert_eq!(
        first,
        UseReservationOutcome::Reserved {
            previous_uses: 0,
            new_uses: 1,
            fulfilled: false,
        }
    );

    let second = store.reserve_use("agreement:urn:2", Some(2)).await.unwrap();
    assert_eq!(
        second,
        UseReservationOutcome::Reserved {
            previous_uses: 1,
            new_uses: 2,
            fulfilled: true,
        }
    );

    let after = store.get_group("agreement:urn:2").await.unwrap().unwrap();
    assert_eq!(after.status, PolicyGroupStatus::Fulfilled);
    assert_eq!(after.current_uses(), 2);

    let third = store.reserve_use("agreement:urn:2", Some(2)).await.unwrap();
    assert_eq!(
        third,
        UseReservationOutcome::Inactive {
            status: PolicyGroupStatus::Fulfilled,
        }
    );
}

/// Refunding the final reserved use reopens a `FULFILLED` group, while never reopening `REVOKED`.
#[tokio::test]
async fn refunding_after_fulfillment_reopens_active_without_reopening_revoked() {
    let store = InMemoryPolicyGroupStore::new();
    store
        .put_group(&new_group("agreement:urn:3", Some(1), true))
        .await
        .unwrap();

    let reserved = store.reserve_use("agreement:urn:3", Some(1)).await.unwrap();
    assert!(matches!(
        reserved,
        UseReservationOutcome::Reserved {
            fulfilled: true,
            ..
        }
    ));

    store.refund_use("agreement:urn:3").await.unwrap();
    let reopened = store.get_group("agreement:urn:3").await.unwrap().unwrap();
    assert_eq!(reopened.status, PolicyGroupStatus::Active);
    assert_eq!(reopened.current_uses(), 0);

    store
        .set_group_status("agreement:urn:3", PolicyGroupStatus::Revoked)
        .await
        .unwrap();
    store.refund_use("agreement:urn:3").await.unwrap();
    let still_revoked = store.get_group("agreement:urn:3").await.unwrap().unwrap();
    assert_eq!(still_revoked.status, PolicyGroupStatus::Revoked);
}

/// Unbounded `odrl:count` tracking increments `uses` without marking the group `FULFILLED`.
#[tokio::test]
async fn unbounded_count_reservations_increment_uses_without_fulfilling() {
    let store = InMemoryPolicyGroupStore::new();
    store
        .put_group(&new_group("agreement:urn:4", None, true))
        .await
        .unwrap();

    for i in 0..3 {
        let out = store.reserve_use("agreement:urn:4", None).await.unwrap();
        assert_eq!(
            out,
            UseReservationOutcome::Reserved {
                previous_uses: i,
                new_uses: i + 1,
                fulfilled: false,
            }
        );
    }
    let stored = store.get_group("agreement:urn:4").await.unwrap().unwrap();
    assert_eq!(stored.status, PolicyGroupStatus::Active);
    assert_eq!(stored.current_uses(), 3);
}

/// `backend: none` and `NoopCache` require no Redis connection and delegate directly.
#[tokio::test]
async fn cached_store_with_noop_cache_passes_through_without_redis() {
    let inner: Arc<dyn PolicyGroupStoreTrait> = Arc::new(InMemoryPolicyGroupStore::new());
    let no_cache = CacheConfig {
        backend: CacheBackend::None,
        ..CacheConfig::default()
    };
    let wrapped = PolicyGroupCacheBuilder::wrap(inner, &no_cache, None)
        .await
        .unwrap();
    let noop_decorated = CachedPolicyGroupStore::new(wrapped, NoopCache::new());

    noop_decorated
        .put_group(&new_group("agreement:urn:5", Some(3), true))
        .await
        .unwrap();
    let loaded = noop_decorated
        .get_group("agreement:urn:5")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.usage_limit(), Some(3));
}

/// L2 read-through cache serves hits without touching DB, evicts on status change, and degrades cleanly on outages.
#[tokio::test]
async fn cached_store_serves_l2_hits_evicts_on_status_change_and_survives_cache_errors() {
    let primary = Arc::new(InMemoryPolicyGroupStore::new());
    let saved = primary
        .put_group(&new_group("agreement:urn:6", Some(2), true))
        .await
        .unwrap();

    let mut mock_db = MockPolicyGroupStoreTrait::new();
    let expected = saved.clone();
    mock_db
        .expect_get_group()
        .times(1)
        .returning(move |_| Ok(Some(expected.clone())));
    mock_db
        .expect_set_group_status()
        .times(1)
        .returning(|_, _| Ok(()));

    let l2 = RecordingCache::default();
    let store = CachedPolicyGroupStore::new(Arc::new(mock_db), l2.clone());

    // First read misses L2, populates it from DB; second read hits L2 without calling mock_db again.
    let first = store.get_group("agreement:urn:6").await.unwrap().unwrap();
    let second = store.get_group("agreement:urn:6").await.unwrap().unwrap();
    assert_eq!(first, second);
    assert_eq!(l2.items.lock().unwrap().len(), 1);

    // Status change evicts L2 entry.
    store
        .set_group_status("agreement:urn:6", PolicyGroupStatus::Revoked)
        .await
        .unwrap();
    assert!(l2.items.lock().unwrap().is_empty());

    // Cache outage degrades gracefully to primary store instead of failing requests.
    l2.fail.store(true, Ordering::SeqCst);
    let resilient = CachedPolicyGroupStore::new(primary, l2);
    let fallback = resilient
        .get_group("agreement:urn:6")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(fallback.group_id, "agreement:urn:6");
}
