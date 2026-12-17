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

//! Data access gates over one agreement, backed by `InMemoryPolicyGroupStore` and the real PDP.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use chrono::{DateTime, Utc};
use common::extensions::{ExtensionContext, ExtensionsConfig};
use dataplane::proxy::{DataAccessGate, ResolvedTransferPolicies, TransferPolicyPortTrait};
use policy_api::entities::{
    CompiledPolicyGroup, CompiledPolicyItem, ContextPart, HeldCredentials, NewCompiledPolicyGroup,
    PolicyFamily, PolicyGroupStatus, UseReservationOutcome, VerifiedCredential,
};
use policy_api::odrl::{OdrlConstraint, OdrlPolicy};
use policy_api::services::credentials::{CredentialSource, PeerCredentialsTrait};
use policy_api::services::group_store::PolicyGroupStoreTrait;
use policy_api::setup::FrozenExtensions;
use policy_engine::PolicyEngine;
use policy_store::InMemoryPolicyGroupStore;
use urn::Urn;
use ymir_core::errors::{Errors, NotFoundExt, Outcome};

/// Test adapter bridging [`InMemoryPolicyGroupStore`] to [`TransferPolicyPortTrait`].
pub struct InMemoryTransferPolicyPort {
    agreement_id: String,
    group_id: String,
    store: Arc<InMemoryPolicyGroupStore>,
    loads: Arc<AtomicUsize>,
}

impl InMemoryTransferPolicyPort {
    pub fn new(agreement_id: &str, store: Arc<InMemoryPolicyGroupStore>) -> Self {
        Self {
            agreement_id: agreement_id.to_string(),
            group_id: CompiledPolicyGroup::agreement_group_id(agreement_id),
            store,
            loads: Arc::new(AtomicUsize::new(0)),
        }
    }

    pub fn loads(&self) -> Arc<AtomicUsize> {
        self.loads.clone()
    }
}

#[async_trait::async_trait]
impl TransferPolicyPortTrait for InMemoryTransferPolicyPort {
    async fn resolve_group(&self, _transfer_process_id: &Urn) -> Outcome<ResolvedTransferPolicies> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        let group = self
            .store
            .get_group(&self.group_id)
            .await?
            .or_not_found(&self.group_id, "compiled policy group")?;
        Ok(ResolvedTransferPolicies {
            agreement_id: self.agreement_id.clone(),
            group,
        })
    }

    async fn reserve_use(
        &self,
        group_id: &str,
        limit: Option<u64>,
    ) -> Outcome<UseReservationOutcome> {
        self.store.reserve_use(group_id, limit).await
    }

    async fn refund_use(&self, group_id: &str) -> Outcome<()> {
        self.store.refund_use(group_id).await
    }
}

struct StubPeerCredentials {
    held: HeldCredentials,
}

#[async_trait::async_trait]
impl PeerCredentialsTrait for StubPeerCredentials {
    async fn credentials(&self, _participant_id: &str) -> Outcome<Vec<VerifiedCredential>> {
        match &self.held {
            HeldCredentials::Verified(creds) => Ok(creds.clone()),
            HeldCredentials::Unknown => Err(Errors::crazy("credential source unavailable")),
        }
    }
}

/// The extension points as at boot, with our engine.
pub fn frozen() -> FrozenExtensions {
    FrozenExtensions::freeze(
        ExtensionContext::bare(),
        ExtensionsConfig::default(),
        |tables| Arc::new(PolicyEngine::new(tables)),
    )
    .expect("the linked pieces freeze")
}

/// A gate over an agreement `did:c` signed, whose one permission holds under `constraints`.
pub fn gate_over(
    constraints: Vec<OdrlConstraint>,
) -> (DataAccessGate, Arc<InMemoryPolicyGroupStore>) {
    gate_holding(constraints, None)
}

/// The same gate, when `did:c` holds `credentials`.
pub fn gate_holding(
    constraints: Vec<OdrlConstraint>,
    credentials: Option<HeldCredentials>,
) -> (DataAccessGate, Arc<InMemoryPolicyGroupStore>) {
    let (gate, store, _) = gate_with_window(constraints, credentials, None);
    (gate, store)
}

/// Builds a gate over a persisted in-memory policy group with optional `valid_until` and load counter.
pub fn gate_with_window(
    constraints: Vec<OdrlConstraint>,
    credentials: Option<HeldCredentials>,
    valid_until: Option<DateTime<Utc>>,
) -> (
    DataAccessGate,
    Arc<InMemoryPolicyGroupStore>,
    Arc<AtomicUsize>,
) {
    let ext = frozen().knowing(ContextPart::Credentials);
    let agreement_id = "urn:agreement:gold";
    let policy = OdrlPolicy::agreement(agreement_id, "urn:dataset:1", "did:p", "did:c")
        .permit("odrl:use", constraints);
    let compiled = Arc::new(ext.compiler.compile(&policy).expect("compiles"));
    let plans = [compiled.clone()];
    let new_group = NewCompiledPolicyGroup {
        group_id: CompiledPolicyGroup::agreement_group_id(agreement_id),
        family: PolicyFamily::Contract,
        status: PolicyGroupStatus::Active,
        assigner: Some("did:p".into()),
        assignee: Some("did:c".into()),
        signed_at: None,
        valid_from: None,
        valid_until,
        runtime_state: NewCompiledPolicyGroup::initial_runtime_state(&plans),
        policies: vec![CompiledPolicyItem {
            seq: 0,
            source_id: agreement_id.into(),
            engine: compiled.engine().to_string(),
            plan: compiled,
        }],
    };
    let store = Arc::new(InMemoryPolicyGroupStore::new());
    futures_util::FutureExt::now_or_never(store.put_group(&new_group))
        .expect("in-memory put completes immediately")
        .expect("group persists");

    let port = Arc::new(InMemoryTransferPolicyPort::new(agreement_id, store.clone()));
    let loads = port.loads();
    let cred_source = match credentials {
        Some(held) => CredentialSource::new(Arc::new(StubPeerCredentials { held })),
        None => CredentialSource::default(),
    };
    let gate = DataAccessGate::new(port, ext.pdp.clone(), cred_source);
    (gate, store, loads)
}
