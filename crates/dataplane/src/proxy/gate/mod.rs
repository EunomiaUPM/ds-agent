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

use std::fmt::{self, Display, Formatter};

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

/// Why the gate refuses an access; its text is the reason recorded in events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Denial {
    /// The agreement could not be read: the same access may be admitted later.
    AgreementNotLoaded,
    /// The use could not be counted: the same access may be admitted later.
    UseNotReserved,
    /// The agreement expired, was revoked or is outside its validity window.
    AgreementInactive,
    /// The policies of the agreement deny it, for these reasons (it may give none).
    Policy(Vec<String>),
}

impl Display for Denial {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Denial::AgreementNotLoaded => {
                f.write_str("the agreement of this transfer could not be loaded")
            }
            Denial::UseNotReserved => f.write_str("the use could not be reserved"),
            Denial::AgreementInactive => f.write_str("the agreement no longer holds"),
            Denial::Policy(reasons) if reasons.is_empty() => f.write_str("denied by policy"),
            Denial::Policy(reasons) => f.write_str(&reasons.join("; ")),
        }
    }
}

/// Gate decision on an incoming data access or push record.
#[derive(Debug, PartialEq, Eq)]
pub enum Admission {
    /// Serve; carries a reservation when the agreement tracks `uses` in `runtime_state`.
    Admitted(Option<UseReservation>),
    /// 403, with why.
    Denied(Denial),
    /// 410: the agreement exhausted its allowed uses.
    Exhausted { agreement_id: String },
}
