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

//! Rules of the outbound RPC flow, by checkpoint: what the RPC body needs, what the role, state and agreement
//! allow, the shape of the message as it will go out, and the peer's answer.

use common::extensions::rules;
use common::validation::{Rule, Validator};
use serde_json::Value;
use std::str::FromStr;

use crate::protocols::dsp::entities::context_rpc::{TransferRpcDomain, TransferRpcTyped};
use crate::protocols::dsp::entities::protocol_fields::TransferProtocolFields;
use crate::protocols::dsp::entities::state_metadata::TransferDSPStateAttribute;
use crate::protocols::dsp::services::validator::{TransferDspRules, TransferRules};

/// Rules of the outbound transfer flow, by checkpoint.
pub struct TransferRpcRules;

#[rules]
impl TransferRpcRules {
    /// The body's `@type` must be the RPC of the message the route sends.
    #[rule("transfer.rpc.*", stage = Shape)]
    pub fn route_matches_body() -> Validator<TransferRpcTyped> {
        Validator::new().ensure(
            "@type",
            "RPC type does not match the endpoint",
            |c: &TransferRpcTyped| &c.message == c.route(),
        )
    }

    /// What a request body must carry before anything is looked up.
    #[rule("transfer.rpc.transfer_request", stage = Shape)]
    pub fn request_input() -> Validator<TransferRpcTyped> {
        Validator::new()
            .ensure_not_empty("associatedAgentPeer", |c: &TransferRpcTyped| {
                c.body.associated_agent_peer.as_deref()
            })
            .ensure_not_empty("providerAddress", |c: &TransferRpcTyped| {
                c.body.provider_address.as_deref()
            })
            .ensure_not_empty("format", |c: &TransferRpcTyped| c.body.format.as_deref())
            .ensure_urn("agreementId", |c: &TransferRpcTyped| {
                c.body.agreement_id.as_deref()
            })
    }

    /// Any other message names the process it moves.
    #[rule(
        "transfer.rpc.transfer_start",
        "transfer.rpc.transfer_completion",
        "transfer.rpc.transfer_suspension",
        "transfer.rpc.transfer_termination",
        stage = Shape
    )]
    pub fn continuation_input() -> Validator<TransferRpcTyped> {
        Validator::new().ensure_urn("@id", |c: &TransferRpcTyped| c.process_id())
    }

    /// Our role and the process state must allow sending it.
    #[rule("transfer.rpc.*", stage = Domain)]
    pub fn may_send() -> Validator<TransferRpcDomain> {
        Validator::new()
            .rule(|f: &TransferRpcDomain| {
                TransferRules::role_may_send(&f.role, &f.typed.message, "role")
            })
            .rule(|f: &TransferRpcDomain| {
                TransferRules::state_transition(
                    f.current_state().as_ref(),
                    &f.typed.message,
                    "state",
                )
            })
    }

    /// The request as it will go out has the DSP shape.
    #[rule("transfer.rpc.transfer_request", stage = Shape, on = Facts)]
    pub fn request_outgoing() -> Validator<TransferRpcDomain> {
        Self::outgoing(TransferDspRules::request_message())
    }

    /// A request goes to the agreement's provider.
    #[rule("transfer.rpc.transfer_request", stage = Domain)]
    pub fn request_counterparty() -> Validator<TransferRpcDomain> {
        Validator::new().rule(|f: &TransferRpcDomain| {
            TransferRules::agreement_counterparty(
                &f.agreement,
                &f.role,
                &f.peer_id,
                "associatedAgentPeer",
            )
        })
    }

    /// A start is sent only from a state that allows it, minding the semaphore.
    #[rule("transfer.rpc.transfer_start", stage = Domain)]
    pub fn start_domain() -> Validator<TransferRpcDomain> {
        Validator::new()
            .rule(|f: &TransferRpcDomain| {
                TransferRules::start_sent_in(&f.role, f.current_state().as_ref(), "state")
            })
            .rule(|f: &TransferRpcDomain| {
                TransferRules::outbound_semaphore(
                    &Self::stored_attribute(f),
                    &f.typed.message,
                    &f.role,
                    "stateAttribute",
                )
            })
    }

    /// Any other message as it will go out carries both pids.
    #[rule(
        "transfer.rpc.transfer_start",
        "transfer.rpc.transfer_completion",
        "transfer.rpc.transfer_suspension",
        "transfer.rpc.transfer_termination",
        stage = Shape,
        on = Facts
    )]
    pub fn continuation_outgoing() -> Validator<TransferRpcDomain> {
        Self::outgoing(TransferDspRules::pids_message())
    }

    /// The answer to a request is the provider's `TransferProcess`, with its new pid.
    #[rule("transfer.rpc.transfer_request", stage = Shape, on = Reply)]
    pub fn request_reply() -> Validator<Value> {
        Validator::new()
            .ensure(
                "@type",
                "the provider must answer with a TransferProcess",
                |v: &Value| v["type"] == "TransferProcess",
            )
            .ensure_not_empty("providerPid", |v: &Value| {
                v["fields"]["providerPid"].as_str()
            })
    }

    /// Runs a message-shape validator on the message as it will be sent.
    fn outgoing(fields: Validator<TransferProtocolFields>) -> Validator<TransferRpcDomain> {
        Validator::new().rule(move |f: &TransferRpcDomain| fields.check(&f.outgoing.fields))
    }

    fn stored_attribute(domain: &TransferRpcDomain) -> TransferDSPStateAttribute {
        domain
            .process
            .as_ref()
            .and_then(|p| p.state_metadata().attribute.as_deref())
            .and_then(|s| TransferDSPStateAttribute::from_str(s).ok())
            .unwrap_or(TransferDSPStateAttribute::OnRequest)
    }
}
