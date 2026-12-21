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

//! The agreement agent's published contract: the agreements a transfer runs under, their states
//! and the notice every replica hears when one ends.

pub mod notices;
pub mod remote;
pub mod views;

use async_trait::async_trait;
use urn::Urn;
use ymir_core::errors::Outcome;

pub use notices::{AgreementChange, AgreementNoticesTrait};
pub use views::{AgreementState, HeldAgreement, StoredAgreement};

/// Agreements by id, whoever owns them: the agreement is what fixes a transfer.
#[mockall::automock]
#[async_trait]
pub trait AgreementFacadeTrait: Send + Sync {
    /// The agreement while it holds, with the window it holds in; an error once it ended.
    async fn get_agreement(&self, agreement_id: &Urn) -> Outcome<HeldAgreement>;

    /// Persisted compiled policy group JSON for `agreement_id`, avoiding JSON-LD re-parsing.
    async fn get_compiled_group(&self, agreement_id: &Urn) -> Outcome<Option<serde_json::Value>>;

    /// Ends the agreement because its uses ran out; it permits nothing more.
    async fn fulfill_agreement(&self, agreement_id: &Urn) -> Outcome<()>;
}

#[cfg(test)]
mod tests;
