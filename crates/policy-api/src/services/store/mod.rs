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

//! The store: finds and compiles the policies of a target. Each agent implements it for the
//! targets it holds.

use std::sync::Arc;

use ymir_core::errors::Outcome;

use crate::compiled::CompiledPolicy;
use crate::entities::PolicyTarget;

/// A failure or no policy at all both deny: without a policy nothing is permitted.
#[mockall::automock]
#[async_trait::async_trait]
pub trait PolicyStoreTrait: Send + Sync {
    async fn policies(&self, target: &PolicyTarget) -> Outcome<Vec<Arc<CompiledPolicy>>>;
}
