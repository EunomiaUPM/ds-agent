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

//! The checkpoints of the outbound RPC flow: one per message a user makes us send. Offering
//! and agreeing as provider need negotiation granted by governance.

use common::extensions::checkpoint;

use crate::protocols::dsp::entities::message_types::NegotiationRpcMessage;
use crate::protocols::dsp::services::rpc_flow::service::NegotiationRpcFlow;

checkpoint!(
    "negotiation.rpc.request_init",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::RequestInit,
    owned
);
checkpoint!(
    "negotiation.rpc.request",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::Request,
    owned
);
checkpoint!(
    "negotiation.rpc.offer_init",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::OfferInit,
    policy = ContractNegotiation,
    owned
);
checkpoint!(
    "negotiation.rpc.offer",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::Offer,
    policy = ContractNegotiation,
    owned
);
checkpoint!(
    "negotiation.rpc.acceptance",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::Acceptance,
    owned
);
checkpoint!(
    "negotiation.rpc.agreement",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::Agreement,
    policy = ContractNegotiation,
    owned
);
checkpoint!(
    "negotiation.rpc.verification",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::Verification,
    owned
);
checkpoint!(
    "negotiation.rpc.finalization",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::Finalization,
    owned
);
checkpoint!(
    "negotiation.rpc.termination",
    flow = NegotiationRpcFlow,
    key = NegotiationRpcMessage::Termination,
    owned
);
