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

//! `AgreementPolicyStore` and `DataAccessAgreements` reading persisted `CompiledPolicyGroup`s
//! without re-parsing JSON-LD, and querying the credentials PIP only on demand.

use std::str::FromStr;
use std::sync::Arc;

use chrono::Utc;
use common_access::facades::agreement::MockAgreementFacadeTrait;
use common_test_utils::scopes::TestUsers;
use compact_str::CompactString;
use dataplane::proxy::TransferPolicyPortTrait;
use dataplane_api::entities::TransferDirection;
use dataplane_api::entities::TransferRole;
use policy_api::compiled::{CompiledCache, CompiledPolicy, CustomEnginePlan};
use policy_api::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, ContextPart, NewCompiledPolicyGroup, PolicyFamily,
    PolicyGroupStatus, PolicyTarget, UseReservationOutcome,
};
use policy_api::odrl::PolicyKind;
use policy_api::services::compiler::MockPolicyCompilerTrait;
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_api::services::store::PolicyStoreTrait;
use policy_store::InMemoryPolicyGroupStore;
use serde_json::json;
use transfer_agent::data::repo::transfer_process::MockTransferProcessRepoTrait;
use transfer_agent::entities::ids::{ParticipantId, TransferProcessId};
use transfer_agent::entities::protocol::{
    ProtocolId, ProtocolState, StateMetadata, TransferCorrelation,
};
use transfer_agent::entities::transfer_process::TransferProcess;
use transfer_agent::protocols::dsp::entities::context_common::DIRECTION_PROPERTY;
use transfer_agent::services::data_access::DataAccessAgreements;
use transfer_agent::services::policy_store::AgreementPolicyStore;
use urn::Urn;

const AGREEMENT_URN: &str = "urn:uuid:44444444-4444-4444-4444-000000000099";
const PROCESS_URN: &str = "urn:uuid:55555555-5555-4555-8555-000000000099";

fn build_group(needs: Vec<ContextPart>, status: PolicyGroupStatus) -> NewCompiledPolicyGroup {
    let plan = Arc::new(CompiledPolicy::for_engine(CustomEnginePlan {
        id: AGREEMENT_URN.into(),
        engine: "eunomia-odrl/v1".into(),
        kind: PolicyKind::Agreement,
        per_access: false,
        required_parts: needs,
        state_keys: Vec::new(),
        usage_limit: None,
        fixed_valid_until: None,
        commitments: Vec::new(),
        payload: json!({"ready": true}),
    }));
    NewCompiledPolicyGroup {
        group_id: CompiledPolicyGroup::agreement_group_id(AGREEMENT_URN),
        family: PolicyFamily::Contract,
        status,
        assigner: Some("did:web:provider".into()),
        assignee: Some("did:web:consumer".into()),
        signed_at: Some(Utc::now()),
        valid_from: None,
        valid_until: None,
        runtime_state: json!({}),
        policies: vec![CompiledPolicyItem {
            seq: 0,
            source_id: AGREEMENT_URN.into(),
            engine: "eunomia-odrl/v1".into(),
            plan,
        }],
    }
}

fn process_for_agreement(agreement_id: Urn) -> TransferProcess {
    let now = Utc::now();
    let mut corr = TransferCorrelation::empty();
    corr.agreement_id = Some(agreement_id);
    corr.peer_participant_id = Some(ParticipantId::new("did:web:consumer"));
    TransferProcess::rehydrate(
        TransferProcessId::new(Urn::from_str(PROCESS_URN).unwrap()),
        TestUsers::owner("tenant-1"),
        TransferRole::Provider,
        now,
        now,
        0,
        ProtocolId::Dsp2025_1,
        ProtocolState(CompactString::from("dspace:STARTED")),
        StateMetadata::empty(),
        corr,
        json!({ DIRECTION_PROPERTY: TransferDirection::Pull }),
        None,
    )
}

/// Persisted compiled policy groups are served straight from the store without calling ODRL/compiler.
#[tokio::test]
async fn persisted_group_is_served_without_calling_agreement_odrl_or_compiler() {
    let groups = Arc::new(InMemoryPolicyGroupStore::new());
    groups
        .put_group(&build_group(
            vec![ContextPart::Clock],
            PolicyGroupStatus::Active,
        ))
        .await
        .unwrap();

    // Bare mocks panic if touched: proves zero JSON-LD fetch and zero recompilation.
    let agreements = Arc::new(MockAgreementFacadeTrait::new());
    let compiler = Arc::new(MockPolicyCompilerTrait::new());
    let store = AgreementPolicyStore::new(agreements, compiler, Arc::new(CompiledCache::new(16)))
        .with_groups(groups.clone(), false);

    let loaded = store
        .policies(&PolicyTarget::Agreement(AGREEMENT_URN.into()))
        .await
        .unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].id(), AGREEMENT_URN);

    // Revoking the persisted group immediately denies loading.
    groups
        .set_group_status(
            &CompiledPolicyGroup::agreement_group_id(AGREEMENT_URN),
            PolicyGroupStatus::Revoked,
        )
        .await
        .unwrap();
    assert!(
        store
            .policies(&PolicyTarget::Agreement(AGREEMENT_URN.into()))
            .await
            .is_err()
    );
}

/// Standalone transfer materializes a remote compiled group locally without invoking the compiler.
#[tokio::test]
async fn remote_compiled_group_is_materialized_locally_without_jsonld_compilation() {
    let origin = InMemoryPolicyGroupStore::new();
    let remote_group = origin
        .put_group(&build_group(
            vec![ContextPart::Clock],
            PolicyGroupStatus::Active,
        ))
        .await
        .unwrap();
    let serialized = serde_json::to_value(&remote_group).unwrap();

    let mut agreements = MockAgreementFacadeTrait::new();
    agreements
        .expect_get_compiled_group()
        .times(1)
        .returning(move |_| Ok(Some(serialized.clone())));

    let local_groups = Arc::new(InMemoryPolicyGroupStore::new());
    let compiler = Arc::new(MockPolicyCompilerTrait::new());
    let store = AgreementPolicyStore::new(
        Arc::new(agreements),
        compiler,
        Arc::new(CompiledCache::new(16)),
    )
    .with_groups(local_groups.clone(), true);

    // First call fetches remote group JSON once and materializes locally; second call hits local store.
    let first = store
        .policies(&PolicyTarget::Agreement(AGREEMENT_URN.into()))
        .await
        .unwrap();
    let second = store
        .policies(&PolicyTarget::Agreement(AGREEMENT_URN.into()))
        .await
        .unwrap();
    assert_eq!(first, second);
    assert!(
        local_groups
            .get_group(&CompiledPolicyGroup::agreement_group_id(AGREEMENT_URN))
            .await
            .unwrap()
            .is_some()
    );
}

/// `DataAccessAgreements` resolves persisted groups, reserves uses up to `FULFILLED`, and reopens on refund.
#[tokio::test]
async fn data_access_agreements_reserves_and_refunds_uses_through_policy_port() {
    let agreement_urn = Urn::from_str(AGREEMENT_URN).unwrap();
    let process_urn = Urn::from_str(PROCESS_URN).unwrap();

    let groups = Arc::new(InMemoryPolicyGroupStore::new());
    let mut group = build_group(vec![ContextPart::Usage], PolicyGroupStatus::Active);
    group.runtime_state = json!({"uses": 0, "usage_limit": 2});
    groups.put_group(&group).await.unwrap();

    let mut processes = MockTransferProcessRepoTrait::new();
    processes
        .expect_get_transfer_process_by_id()
        .returning(move |_, _| Ok(Some(process_for_agreement(agreement_urn.clone()))));
    let store = Arc::new(
        AgreementPolicyStore::new(
            Arc::new(MockAgreementFacadeTrait::new()),
            Arc::new(MockPolicyCompilerTrait::new()),
            Arc::new(CompiledCache::new(16)),
        )
        .with_groups(groups.clone(), false),
    );
    let port = DataAccessAgreements::new(
        Arc::new(processes),
        Arc::new(MockAgreementFacadeTrait::new()),
        store,
        None,
    );

    let resolved = port.resolve_group(&process_urn).await.unwrap();
    let gid = resolved.group.group_id.clone();
    assert_eq!(resolved.agreement_id, AGREEMENT_URN);

    assert_eq!(
        port.reserve_use(&gid, Some(2)).await.unwrap(),
        UseReservationOutcome::Reserved {
            previous_uses: 0,
            new_uses: 1,
            fulfilled: false,
        }
    );
    assert_eq!(
        port.reserve_use(&gid, Some(2)).await.unwrap(),
        UseReservationOutcome::Reserved {
            previous_uses: 1,
            new_uses: 2,
            fulfilled: true,
        }
    );

    // Raw resolution keeps `Fulfilled` visible so the PEP emits 410 Gone + `UsesExhausted`.
    let fulfilled = port.resolve_group(&process_urn).await.unwrap();
    assert_eq!(fulfilled.group.status, PolicyGroupStatus::Fulfilled);

    // Refunding an unserved final use reopens the group to `Active`.
    port.refund_use(&gid).await.unwrap();
    let reopened = port.resolve_group(&process_urn).await.unwrap();
    assert_eq!(reopened.group.status, PolicyGroupStatus::Active);
    assert_eq!(reopened.group.current_uses(), 1);
}
