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

//! What both transfer flows say about the process and connector a message refers to.

use dataplane_api::entities::TransferProfile;

use crate::entities::transfer_process::TransferProcess;

/// Process property where the direction fixed by the request is kept.
pub const DIRECTION_PROPERTY: &str = "transferDirection";

/// Process property where the requested format is kept: it picks the data plane.
pub const FORMAT_PROPERTY: &str = "format";

/// The profile of a stored process, from the format its request asked for.
pub struct StoredProfile;

impl StoredProfile {
    pub fn of(process: &TransferProcess) -> Option<TransferProfile> {
        TransferProfile::of_format(process.properties().get(FORMAT_PROPERTY)?.as_str()?)
    }
}

/// Whether the local process for this transfer already exists or must be minted.
#[derive(Debug)]
pub enum TransferContextProcessSlot {
    Existing(Box<TransferProcess>),
    New { consumer_pid: String },
}

/// The connector backing this transfer is part of the dataplane contract.
pub use dataplane_api::entities::TransferContextConnectorRole;
