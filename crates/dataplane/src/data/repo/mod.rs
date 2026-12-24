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

//! Repository ports and their errors.

pub mod connector_use;
pub mod dataplane_field;
pub mod dataplane_transfer;
pub mod dataplane_transfer_log;
pub mod transfer_event;

pub use connector_use::{ConnectorUse, ConnectorUseRepoTrait};
pub use dataplane_field::{DataplaneFieldRepoErrors, DataplaneFieldRepoTrait};
pub use dataplane_transfer::{DataplaneTransfersRepo, DataplaneTransfersRepoErrors};
pub use dataplane_transfer_log::{DataplaneTransferLogsRepo, DataplaneTransferLogsRepoErrors};
pub use transfer_event::{TransferEventRepo, TransferEventRepoErrors};
