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

//! The checkpoints of the outbound RPC flow: one per message; all but a request act on a stored
//! process.

use common::extensions::checkpoint;

use crate::protocols::dsp::entities::message_types::TransferDSPMessageType;
use crate::protocols::dsp::services::rpc_flow::service::TransferRpcFlow;

checkpoint!(
    "transfer.rpc.transfer_request",
    flow = TransferRpcFlow,
    key = TransferDSPMessageType::TransferRequestMessage,
    owned
);
checkpoint!(
    "transfer.rpc.transfer_start",
    flow = TransferRpcFlow,
    key = TransferDSPMessageType::TransferStartMessage,
    owned
);
checkpoint!(
    "transfer.rpc.transfer_completion",
    flow = TransferRpcFlow,
    key = TransferDSPMessageType::TransferCompletionMessage,
    owned
);
checkpoint!(
    "transfer.rpc.transfer_suspension",
    flow = TransferRpcFlow,
    key = TransferDSPMessageType::TransferSuspensionMessage,
    owned
);
checkpoint!(
    "transfer.rpc.transfer_termination",
    flow = TransferRpcFlow,
    key = TransferDSPMessageType::TransferTerminationMessage,
    owned
);
