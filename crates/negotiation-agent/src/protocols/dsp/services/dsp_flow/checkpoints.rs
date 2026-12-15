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

//! The checkpoints of the inbound DSP flow: one per message a peer sends us.

use common::extensions::checkpoint;

use crate::protocols::dsp::entities::message_types::NegotiationMessageType;
use crate::protocols::dsp::services::dsp_flow::service::NegotiationDspFlow;

checkpoint!(
    "negotiation.dsp.contract_request",
    flow = NegotiationDspFlow,
    key = NegotiationMessageType::ContractRequestMessage,
    policy = ContractNegotiation,
    owned
);
checkpoint!(
    "negotiation.dsp.contract_offer",
    flow = NegotiationDspFlow,
    key = NegotiationMessageType::ContractOfferMessage,
    owned
);
checkpoint!(
    "negotiation.dsp.event_accepted",
    flow = NegotiationDspFlow,
    key = NegotiationMessageType::EventAccepted,
    owned
);
checkpoint!(
    "negotiation.dsp.event_finalized",
    flow = NegotiationDspFlow,
    key = NegotiationMessageType::EventFinalized,
    owned
);
checkpoint!(
    "negotiation.dsp.contract_agreement",
    flow = NegotiationDspFlow,
    key = NegotiationMessageType::ContractAgreementMessage,
    owned
);
checkpoint!(
    "negotiation.dsp.contract_agreement_verification",
    flow = NegotiationDspFlow,
    key = NegotiationMessageType::ContractAgreementVerificationMessage,
    owned
);
checkpoint!(
    "negotiation.dsp.contract_negotiation_termination",
    flow = NegotiationDspFlow,
    key = NegotiationMessageType::ContractNegotiationTerminationMessage,
    owned
);
