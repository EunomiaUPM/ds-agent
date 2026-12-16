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

//! Dataplane Policy Enforcement Point (`DataAccessGate`) and its decoupled policy port.

pub mod service;

pub use service::DataAccessGate;

use policy_api::entities::{CompiledPolicyGroup, UseReservationOutcome};
use urn::Urn;
use ymir_core::errors::Outcome;

/// Compiled policy group and agreement identifier resolved for a transfer process.
#[derive(Debug, Clone)]
pub struct ResolvedTransferPolicies {
    pub agreement_id: String,
    pub group: CompiledPolicyGroup,
}

/// Port through which the dataplane PEP resolves compiled policy groups and mutates
/// `runtime_state`, keeping `dataplane` decoupled from control-plane agents and storage adapters.
#[mockall::automock]
#[async_trait::async_trait]
pub trait TransferPolicyPortTrait: Send + Sync + 'static {
    /// Resolves the agreement identifier and persisted compiled policy group of `transfer_process_id`.
    async fn resolve_group(&self, transfer_process_id: &Urn) -> Outcome<ResolvedTransferPolicies>;

    /// Atomically reserves one use on `group_id`, transitioning to `FULFILLED` once `limit` is reached.
    async fn reserve_use(
        &self,
        group_id: &str,
        limit: Option<u64>,
    ) -> Outcome<UseReservationOutcome>;

    /// Refunds a previously reserved use when upstream delivery failed before serving data.
    async fn refund_use(&self, group_id: &str) -> Outcome<()>;
}

/// Reserved use slot on a stateful agreement; refunded when the upstream payload is not served.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseReservation {
    pub agreement_id: String,
    pub group_id: String,
}

/// Gate decision on an incoming data access or push record.
#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    /// Serve; carries a reservation when the agreement tracks `uses` in `runtime_state`.
    Admitted(Option<UseReservation>),
    /// 403, with the evaluation reasons.
    Denied(String),
    /// 410: the agreement exhausted its allowed uses.
    Exhausted { agreement_id: String },
}
