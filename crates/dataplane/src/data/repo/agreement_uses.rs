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

//! The snapshot of the agreements' uses, so a flushed Redis loses none (A5).

use ymir_core::errors::Outcome;

#[mockall::automock]
#[async_trait::async_trait]
pub trait AgreementUsesRepoTrait: Send + Sync + 'static {
    /// The uses last saved, if any.
    async fn uses(&self, agreement_id: &str) -> Outcome<Option<u64>>;

    /// Saves the count, never below what is already saved.
    async fn save(&self, agreement_id: &str, uses: u64, limit: Option<u64>) -> Outcome<()>;
}
