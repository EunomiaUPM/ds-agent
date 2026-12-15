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

//! The last stage of a checkpoint: `common::flow` only knows that it may reject.

use crate::flow::FlowTrait;
use crate::validation::Violations;

/// Decides whether the facts of a checkpoint may go on; `policy-api` implements it.
#[async_trait::async_trait]
pub trait PolicyStageTrait<F: FlowTrait>: Send + Sync {
    /// Called after every rule passed, before `send`; a rejection is answered with 403.
    async fn authorize(
        &self,
        caller: &F::Caller,
        key: &F::Key,
        facts: &F::Facts,
    ) -> Result<(), Violations>;
}
