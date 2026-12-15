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

//! The checkpoints of the inbound DSP flow: one per message, all acting on a stored process.

use common::extensions::checkpoint;

use crate::protocols::dsp::entities::message_types::TransferDSPMessageType;
use crate::protocols::dsp::services::dsp_flow::service::TransferDspFlow;

checkpoint!(
    "transfer.dsp.transfer_request",
    flow = TransferDspFlow,
    key = TransferDSPMessageType::TransferRequestMessage,
    policy = TransferStart,
    owned
);
checkpoint!(
    "transfer.dsp.transfer_start",
    flow = TransferDspFlow,
    key = TransferDSPMessageType::TransferStartMessage,
    policy = TransferStart,
    owned
);
checkpoint!(
    "transfer.dsp.transfer_completion",
    flow = TransferDspFlow,
    key = TransferDSPMessageType::TransferCompletionMessage,
    owned
);
checkpoint!(
    "transfer.dsp.transfer_suspension",
    flow = TransferDspFlow,
    key = TransferDSPMessageType::TransferSuspensionMessage,
    owned
);
checkpoint!(
    "transfer.dsp.transfer_termination",
    flow = TransferDspFlow,
    key = TransferDSPMessageType::TransferTerminationMessage,
    owned
);
