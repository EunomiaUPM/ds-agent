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

//! Process, log, event and connector use cases, and the events the dataplane emits.

pub mod connector_uses;
pub mod dataplane_transfer_logs;
pub mod dataplane_transfers;
pub mod events;
pub mod transfer_events;

pub use connector_uses::{ConnectorUsesService, ConnectorUsesServiceTrait};
pub use dataplane_transfer_logs::{DataplaneTransferLogServiceTrait, DataplaneTransferLogsService};
pub use dataplane_transfers::{DataplaneTransferService, DataplaneTransferServiceTrait};
pub use events::DataplaneEvents;
pub use transfer_events::{TransferEventServiceTrait, TransferEventsService};
