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

use common_web::well_known::rpc::WellKnownRPCRequest;
use ymir_core::errors::Outcome;

#[allow(clippy::module_inception)]
pub mod well_known_rpc_facade;

/// Where a peer serves the current DSP version, as its well-known document says.
#[mockall::automock]
#[async_trait::async_trait]
pub trait WellKnownRPCFacadeTrait: Send + Sync {
    async fn resolve_dataspace_current_path(&self, input: &WellKnownRPCRequest) -> Outcome<String>;
}
