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

//! What a data plane tells the control plane back, whatever its modality.

use urn::Urn;

use crate::entities::DataAddressDto;

/// Lifecycle event observed on the data path or in an asynchronous driver hook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataplaneSignal {
    /// A data plane that prepares asynchronously is ready; in push, where to receive.
    Prepared {
        transfer_process_id: Urn,
        address: Option<DataAddressDto>,
    },
    /// A data plane that starts asynchronously is moving data; in pull, where to read.
    Started {
        transfer_process_id: Urn,
        address: Option<DataAddressDto>,
    },
    /// A `FINITE` transfer fulfilled its single-shot delivery and should move to `COMPLETED`.
    Completed { transfer_process_id: Urn },
    /// An active transfer suffered a permanent failure or exhausted `maxRetries` and should
    /// move to `TERMINATED`.
    Failed {
        transfer_process_id: Urn,
        code: String,
        reason: String,
    },
    /// The agreement's uses ran out at this transfer: the agreement is fulfilled.
    UsesExhausted {
        transfer_process_id: Urn,
        agreement_id: String,
    },
}

impl DataplaneSignal {
    pub fn transfer_process_id(&self) -> &Urn {
        match self {
            Self::Prepared {
                transfer_process_id,
                ..
            }
            | Self::Started {
                transfer_process_id,
                ..
            }
            | Self::Completed {
                transfer_process_id,
            }
            | Self::Failed {
                transfer_process_id,
                ..
            }
            | Self::UsesExhausted {
                transfer_process_id,
                ..
            } => transfer_process_id,
        }
    }
}
