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

//! Rules of the outbound RPC flow: what the RPC body needs, what our role and state allow, the
//! shape of the message as it will go out, and the peer's answer.

use common::extensions::rules;
use common::validation::Validator;
use serde_json::Value;

use crate::protocols::dsp::entities::context_rpc::{NegotiationRpcDomain, NegotiationRpcTyped};
use crate::protocols::dsp::entities::message_types::{
    NegotiationMessageType, NegotiationRpcMessage,
};
use crate::protocols::dsp::entities::protocol_fields::NegotiationProtocolFields;
use crate::protocols::dsp::services::validator::{NegotiationDspRules, NegotiationRules};

/// Rules of the outbound negotiation flow.
pub struct NegotiationRpcRules;

#[rules]
impl NegotiationRpcRules {
    /// The body's `@type` must be the RPC the route serves.
    #[rule("negotiation.rpc.*", stage = Shape)]
    pub fn route_matches_body() -> Validator<NegotiationRpcTyped> {
        Validator::new().ensure(
            "@type",
            "RPC type does not match the endpoint",
            |t: &NegotiationRpcTyped| t.message == t.route(),
        )
    }

    /// Opening a negotiation as consumer: the offer, the peer and its address.
    #[rule("negotiation.rpc.request_init", stage = Shape)]
    pub fn request_init_input() -> Validator<NegotiationRpcTyped> {
        Self::body_shape(NegotiationRpcMessage::RequestInit)
    }

    /// Opening a negotiation as provider: the offer, the peer and its address.
    #[rule("negotiation.rpc.offer_init", stage = Shape)]
    pub fn offer_init_input() -> Validator<NegotiationRpcTyped> {
        Self::body_shape(NegotiationRpcMessage::OfferInit)
    }

    /// A counter-request or counter-offer: the process and the offer.
    #[rule("negotiation.rpc.request", "negotiation.rpc.offer", stage = Shape)]
    pub fn offer_input() -> Validator<NegotiationRpcTyped> {
        Self::body_shape(NegotiationRpcMessage::Offer)
    }

    /// Any other message names the process it moves.
    #[rule(
        "negotiation.rpc.acceptance",
        "negotiation.rpc.agreement",
        "negotiation.rpc.verification",
        "negotiation.rpc.finalization",
        "negotiation.rpc.termination",
        stage = Shape
    )]
    pub fn continuation_input() -> Validator<NegotiationRpcTyped> {
        Self::body_shape(NegotiationRpcMessage::Termination)
    }

    /// Our role and the process state must allow sending it.
    #[rule("negotiation.rpc.*", stage = Domain)]
    pub fn may_send() -> Validator<NegotiationRpcDomain> {
        Validator::new()
            .rule(|f: &NegotiationRpcDomain| {
                NegotiationRules::may_send(f.role, f.outgoing.message, "role")
            })
            .rule(|f: &NegotiationRpcDomain| {
                NegotiationRules::state_transition(
                    f.current_state().as_ref(),
                    &f.outgoing.message,
                    "state",
                )
            })
    }

    /// The request as it will go out has the DSP shape.
    #[rule("negotiation.rpc.request_init", "negotiation.rpc.request", stage = Shape, on = Facts)]
    pub fn request_outgoing() -> Validator<NegotiationRpcDomain> {
        Self::outgoing(NegotiationDspRules::message_shape(
            NegotiationMessageType::ContractRequestMessage,
        ))
    }

    /// The offer as it will go out has the DSP shape.
    #[rule("negotiation.rpc.offer_init", "negotiation.rpc.offer", stage = Shape, on = Facts)]
    pub fn offer_outgoing() -> Validator<NegotiationRpcDomain> {
        Self::outgoing(NegotiationDspRules::message_shape(
            NegotiationMessageType::ContractOfferMessage,
        ))
    }

    /// The agreement as it will go out has the DSP shape.
    #[rule("negotiation.rpc.agreement", stage = Shape, on = Facts)]
    pub fn agreement_outgoing() -> Validator<NegotiationRpcDomain> {
        Self::outgoing(NegotiationDspRules::message_shape(
            NegotiationMessageType::ContractAgreementMessage,
        ))
    }

    /// Events, verification and termination go out with both pids.
    #[rule(
        "negotiation.rpc.acceptance",
        "negotiation.rpc.verification",
        "negotiation.rpc.finalization",
        "negotiation.rpc.termination",
        stage = Shape,
        on = Facts
    )]
    pub fn pids_outgoing() -> Validator<NegotiationRpcDomain> {
        Self::outgoing(NegotiationDspRules::message_shape(
            NegotiationMessageType::ContractNegotiationTerminationMessage,
        ))
    }

    /// The answer to a request opening a negotiation is the provider's, with its pid.
    #[rule("negotiation.rpc.request_init", stage = Shape, on = Reply)]
    pub fn request_init_reply() -> Validator<Value> {
        Self::answered("providerPid")
    }

    /// The answer to an offer opening a negotiation is the consumer's, with its pid.
    #[rule("negotiation.rpc.offer_init", stage = Shape, on = Reply)]
    pub fn offer_init_reply() -> Validator<Value> {
        Self::answered("consumerPid")
    }

    fn answered(pid: &'static str) -> Validator<Value> {
        Validator::new()
            .ensure(
                "@type",
                "the peer must answer with a ContractNegotiation",
                |v: &Value| v["type"] == "ContractNegotiation",
            )
            .ensure_not_empty(pid, move |v: &Value| v["fields"][pid].as_str())
    }

    fn body_shape(message: NegotiationRpcMessage) -> Validator<NegotiationRpcTyped> {
        let offer = |v: Validator<NegotiationRpcTyped>| {
            v.ensure(
                "offer",
                "an offer is required",
                |t: &NegotiationRpcTyped| t.body.offer.as_ref().is_some_and(Value::is_object),
            )
        };
        let peer = Validator::new()
            .ensure_not_empty("associatedAgentPeer", |t: &NegotiationRpcTyped| {
                t.body.associated_agent_peer.as_deref()
            });
        let pid = Validator::new().ensure_urn("@id", |t: &NegotiationRpcTyped| t.process_id());
        match message {
            NegotiationRpcMessage::RequestInit => offer(
                peer.ensure_not_empty("providerAddress", |t: &NegotiationRpcTyped| {
                    t.body.provider_address.as_deref()
                }),
            ),
            NegotiationRpcMessage::OfferInit => offer(
                peer.ensure_not_empty("consumerAddress", |t: &NegotiationRpcTyped| {
                    t.body.consumer_address.as_deref()
                }),
            ),
            NegotiationRpcMessage::Request | NegotiationRpcMessage::Offer => offer(pid),
            _ => pid,
        }
    }

    /// Runs a message-shape validator on the message as it will be sent.
    fn outgoing(fields: Validator<NegotiationProtocolFields>) -> Validator<NegotiationRpcDomain> {
        Validator::new().rule(move |f: &NegotiationRpcDomain| fields.validate(&f.outgoing.fields))
    }
}
