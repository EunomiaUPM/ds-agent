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

//! State transition log.

pub mod service;

pub use service::DataplaneTransferLogsService;

use urn::Urn;
use ymir_core::errors::Outcome;
use ymir_core::types::access::UserInfo;

use crate::entities::dataplane_transfer_logs::DataplaneTransferLogDto;

/// Reading the state transitions of a process.
#[mockall::automock]
#[async_trait::async_trait]
pub trait DataplaneTransferLogServiceTrait: Send + Sync + 'static {
    /// Every transition of the process visible to the caller.
    async fn get_transfer_logs_by_dataplane_process_id(
        &self,
        user: &UserInfo,
        dataplane_process_id: &Urn,
    ) -> Outcome<Vec<DataplaneTransferLogDto>>;
}
